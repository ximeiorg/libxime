// librime 侧的「对齐基准」生成器。
//
// 用法: oracle <shared_dir> <schema_id> <code> [code...]
// 输出: 每个 code 一行 JSON（候选文本数组），例如
//   {"gg":["五","王","玨","琶","环"]}
//
// 只做一件事：把方案包部署进临时用户目录，然后逐条模拟按键、取当前页候选。
// 编译见 build.sh（需要 librime 的头文件与动态库）。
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

    printf("{\"schema\":");
    json_escape(schema, stdout);
    fputs(",\"entries\":[", stdout);
    for (int i = 3; i < argc; ++i) {
        api->clear_composition(session);
        api->simulate_key_sequence(session, argv[i]);
        RIME_STRUCT(RimeContext, ctx);
        RIME_STRUCT(RimeCommit, commit);
        Bool has_commit = api->get_commit(session, &commit);
        if (i > 3) fputs(",", stdout);
        fputs("{\"code\":", stdout);
        json_escape(argv[i], stdout);
        fputs(",\"commit\":", stdout);
        if (has_commit && commit.text && *commit.text) json_escape(commit.text, stdout);
        else fputs("null", stdout);
        fputs(",\"candidates\":[", stdout);
        int page = 0;
        if (api->get_context(session, &ctx)) {
            int total = ctx.menu.num_candidates;
            page = total < 5 ? total : 5; // 与 libxime 侧一致：只比较前 5 条
            for (int c = 0; c < page; ++c) {
                if (c) fputs(",", stdout);
                json_escape(ctx.menu.candidates[c].text, stdout);
            }
            api->free_context(&ctx);
        }
        fputs("]}", stdout);
    }
    fputs("]}\n", stdout);
    api->destroy_session(session);
    api->finalize();
    return 0;
}
