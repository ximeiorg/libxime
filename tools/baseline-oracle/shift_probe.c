// 探针：验证参考实现在「无候选 + Shift/Fn」时到底上屏什么。
//
// 用法: shift_probe <shared_dir> <schema_id> <input> <key_sequence>
// 例:   shift_probe /tmp/rime-wubi-pkg/rime-wubi-2.2.2 wubi86_pinyin zzzzz "{Shift_L}"
#include <rime_api.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc < 5) {
        fprintf(stderr, "usage: %s <shared_dir> <schema_id> <input> <key_sequence>\n", argv[0]);
        return 2;
    }
    const char *shared = argv[1];
    const char *schema = argv[2];
    const char *input = argv[3];
    const char *keys = argv[4];

    RimeApi *api = rime_get_api();
    if (!api) {
        fprintf(stderr, "no rime api\n");
        return 1;
    }

    RIME_STRUCT(RimeTraits, traits);
    traits.shared_data_dir = shared;
    traits.user_data_dir = getenv("PROBE_USER_DIR");
    traits.distribution_name = "probe";
    traits.distribution_code_name = "probe";
    traits.distribution_version = "1.0";
    traits.app_name = "rime.probe";
    api->setup(&traits);
    api->initialize(&traits);
    api->start_maintenance(True);
    api->join_maintenance_thread();

    RimeSessionId session = api->create_session();
    if (!session) {
        fprintf(stderr, "no session\n");
        return 1;
    }
    api->select_schema(session, schema);

    api->simulate_key_sequence(session, input);

    RIME_STRUCT(RimeContext, ctx);
    int candidates = -1;
    if (api->get_context(session, &ctx)) {
        candidates = ctx.menu.num_candidates;
        api->free_context(&ctx);
    }
    printf("输入 %-8s 候选数=%d\n", input, candidates);

    api->simulate_key_sequence(session, keys);

    RIME_STRUCT(RimeCommit, commit);
    if (api->get_commit(session, &commit)) {
        printf("  按键 %-14s → 上屏 [%s]\n", keys, commit.text ? commit.text : "(null)");
        api->free_commit(&commit);
    } else {
        printf("  按键 %-14s → 未上屏\n", keys);
    }

    RIME_STRUCT(RimeContext, after);
    if (api->get_context(session, &after)) {
        printf("  之后：组合=[%s] 候选数=%d\n",
               after.composition.preedit ? after.composition.preedit : "",
               after.menu.num_candidates);
        api->free_context(&after);
    }

    api->destroy_session(session);
    api->finalize();
    return 0;
}
