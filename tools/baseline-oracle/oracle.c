// 候选基准生成器：部署方案包后逐条编码取上屏与候选。
//
// 用法: oracle <shared_dir> <schema_id> <code> [code...]
// 输出: 每个 code 一行 JSON（候选文本数组），例如
//   {"gg":["五","王","玨","琶","环"]}
//
// 只做一件事：把方案包部署进临时用户目录，然后逐条模拟按键、取当前页候选。
// 编译见 build.sh。
#include <rime_api.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

static void json_escape(const char *text, FILE *out) {
    fputc('"', out);
    for (const unsigned char *p = (const unsigned char *)text; *p; ++p) {
        switch (*p) {
            case '"': fputs("\\\"", out); break;
            case '\\': fputs("\\\\", out); break;
            case '\n': fputs("\\n", out); break;
            case '\r': fputs("\\r", out); break;
            case '\t': fputs("\\t", out); break;
            default:
                if (*p < 0x20) fprintf(out, "\\u%04x", *p);
                else fputc(*p, out);
        }
    }
    fputc('"', out);
}

int main(int argc, char **argv) {
    if (argc < 4) {
        fprintf(stderr, "usage: %s <shared_dir> <schema_id> <code>...\n", argv[0]);
        return 2;
    }
    const char *shared = argv[1];
    const char *schema = argv[2];

    RimeApi *rime = rime_get_api();
    if (!rime) {
        fprintf(stderr, "rime_get_api() failed\n");
        return 1;
    }

    RIME_STRUCT(RimeTraits, traits);
    traits.shared_data_dir = shared;
    traits.user_data_dir = shared; // 临时目录由调用方准备（同一目录可写）
    traits.app_name = "rime.align";
    traits.distribution_name = "align";

    rime->setup(&traits);
    RimeApi *api = rime_get_api();
    if (!api) return 1;
    api->initialize(&traits);
    Bool ok = api->start_maintenance(True);
    api->join_maintenance_thread();
    if (!ok) {
        fprintf(stderr, "deployment failed\n");
        return 1;
    }

    RimeSessionId session = api->create_session();
    if (!session) {
        fprintf(stderr, "create_session failed\n");
        return 1;
    }
    if (!api->select_schema(session, schema)) {
        fprintf(stderr, "select_schema(%s) failed\n", schema);
        return 1;
    }

    // 编码来源：`--codes-file <path>` 从文件逐行读（适合上千条抽样），
    // 否则把命令行参数当作编码列表。
    char **codes = NULL;
    int code_count = 0;
    if (argc > 4 && strcmp(argv[3], "--codes-file") == 0) {
        FILE *fp = fopen(argv[4], "r");
        if (!fp) {
            fprintf(stderr, "cannot open codes file: %s\n", argv[4]);
            return 1;
        }
        int capacity = 1024;
        codes = malloc(sizeof(char *) * (size_t)capacity);
        char *line = NULL;
        size_t line_cap = 0;
        ssize_t len;
        while ((len = getline(&line, &line_cap, fp)) != -1) {
            while (len > 0 && (line[len - 1] == '\n' || line[len - 1] == '\r')) line[--len] = '\0';
            if (len == 0) continue;
            if (code_count == capacity) {
                capacity *= 2;
                codes = realloc(codes, sizeof(char *) * (size_t)capacity);
            }
            codes[code_count++] = strdup(line);
        }
        free(line);
        fclose(fp);
    } else {
        codes = &argv[3];
        code_count = argc - 3;
    }

    // 结果先收集：上屏文本要等下一次 process_key 之后才可读
    // （观察到的行为），所以 commit 归因到“上一条编码”。
    // `ORACLE_ROUNDS` > 1 时每轮之间按空格选第一候选上屏，用来比对
    // 「连续上屏之后」的候选变化（用户词典学习会改变下一轮结果）。
    int rounds = 1;
    const char *rounds_env = getenv("ORACLE_ROUNDS");
    if (rounds_env) {
        rounds = atoi(rounds_env);
        if (rounds < 1) rounds = 1;
        if (rounds > 8) rounds = 8;
    }

    typedef struct {
        char *code;
        char *commit;
        char *candidates[64];
        int candidate_count;
        char *round_candidates[8][64];
        int round_count[8];
        char *round_commit[8];
    } Result;
    Result *results = calloc((size_t)code_count, sizeof(Result));
    int previous = -1;

    for (int i = 0; i < code_count; ++i) {
        const char *code = codes[i];

        // 把这一刻能读到的上屏记到上一条编码上（延迟一步的语义）。
        RIME_STRUCT(RimeCommit, pending);
        if (api->get_commit(session, &pending)) {
            if (previous >= 0 && !results[previous].commit && pending.text)
                results[previous].commit = strdup(pending.text);
            api->free_commit(&pending);
        }

        api->clear_composition(session);
        api->simulate_key_sequence(session, code);

        RIME_STRUCT(RimeContext, ctx);
        Result *result = &results[i];
        result->code = strdup(code);
        if (api->get_context(session, &ctx)) {
            int total = ctx.menu.num_candidates;
            int limit = 5;
            const char *page_env = getenv("ORACLE_PAGE");
            if (page_env) limit = atoi(page_env);
            if (limit > 64) limit = 64;
            int page = total < limit ? total : limit;
            for (int c = 0; c < page; ++c)
                if (getenv("ORACLE_COMMENTS") && ctx.menu.candidates[c].comment) {
                    char buf[512];
                    snprintf(buf, sizeof(buf), "%s|%s", ctx.menu.candidates[c].text,
                             ctx.menu.candidates[c].comment);
                    result->candidates[c] = strdup(buf);
                } else {
                    result->candidates[c] = strdup(ctx.menu.candidates[c].text);
                }
            result->candidate_count = page;
            api->free_context(&ctx);
        }
        previous = i;

        // 多轮：每轮重新输入同一编码并记下候选，再按空格选第一候选上屏。
        for (int round = 0; round < rounds; ++round) {
            api->clear_composition(session);
            RIME_STRUCT(RimeCommit, stale);
            if (api->get_commit(session, &stale)) api->free_commit(&stale);
            api->simulate_key_sequence(session, code);
            RIME_STRUCT(RimeContext, rctx);
            int captured = 0;
            if (api->get_context(session, &rctx)) {
                captured = rctx.menu.num_candidates;
                if (captured > 5) captured = 5;
                for (int c = 0; c < captured; ++c)
                    result->round_candidates[round][c] = strdup(rctx.menu.candidates[c].text);
                api->free_context(&rctx);
            }
            result->round_count[round] = captured;
            api->simulate_key_sequence(session, " ");
            RIME_STRUCT(RimeCommit, rcommit);
            if (api->get_commit(session, &rcommit)) {
                if (rcommit.text) result->round_commit[round] = strdup(rcommit.text);
                api->free_commit(&rcommit);
            }
        }
        api->clear_composition(session);
    }

    // 最后一条的上屏要再取一次。
    RIME_STRUCT(RimeCommit, tail);
    if (api->get_commit(session, &tail) && previous >= 0 && !results[previous].commit && tail.text)
        results[previous].commit = strdup(tail.text);
    if (tail.text) api->free_commit(&tail);

    printf("{\"schema\":");
    json_escape(schema, stdout);
    fputs(",\"entries\":[", stdout);
    for (int i = 0; i < code_count; ++i) {
        Result *result = &results[i];
        if (i > 0) fputs(",", stdout);
        fputs("{\"code\":", stdout);
        json_escape(result->code, stdout);
        fputs(",\"commit\":", stdout);
        if (result->commit) json_escape(result->commit, stdout);
        else fputs("null", stdout);
        fputs(",\"candidates\":[", stdout);
        for (int c = 0; c < result->candidate_count; ++c) {
            if (c) fputs(",", stdout);
            json_escape(result->candidates[c], stdout);
        }
        fputs("]", stdout);
        if (rounds > 1) {
            fputs(",\"rounds\":[", stdout);
            for (int round = 0; round < rounds; ++round) {
                if (round) fputs(",", stdout);
                fputs("{\"commit\":", stdout);
                if (result->round_commit[round]) json_escape(result->round_commit[round], stdout);
                else fputs("null", stdout);
                fputs(",\"candidates\":[", stdout);
                for (int c = 0; c < result->round_count[round]; ++c) {
                    if (c) fputs(",", stdout);
                    json_escape(result->round_candidates[round][c], stdout);
                }
                fputs("]}", stdout);
            }
            fputs("]", stdout);
        }
        fputs("}", stdout);
    }
    fputs("]}\n", stdout);

    api->destroy_session(session);
    api->finalize();
    return 0;
}
