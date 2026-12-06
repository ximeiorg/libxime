#include "xime_api.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int fail(const char* message) {
  fprintf(stderr, "c api smoke: %s\n", message);
  return 1;
}

int main(int argc, char** argv) {
  if (argc < 2) {
    return fail("usage: c_api_smoke <data-dir>");
  }
  XimeApi* api = xime_get_api();
  if (!api) {
    return fail("xime_get_api() returned NULL");
  }
  if (api->data_size != (int)(sizeof(XimeApi) - sizeof(int))) {
    return fail("XimeApi data_size mismatch");
  }
  if (!XIME_API_AVAILABLE(api, deploy) || !XIME_API_AVAILABLE(api, get_context)) {
    return fail("required API members are missing");
  }

  XimeTraits traits;
  memset(&traits, 0, sizeof(traits));
  traits.data_size = (int)(sizeof(traits) - sizeof(traits.data_size));
  traits.user_data_dir = argv[1];
  traits.shared_data_dir = argv[1];
  api->initialize(&traits);
  if (!api->deploy()) {
    return fail("deploy failed");
  }

  XimeSession* flat = xime_create_session();
  if (!flat) {
    return fail("flat create_session failed");
  }
  {
    float off_x[1] = {0.0f};
    float off_y[1] = {0.0f};
    if (!xime_set_correction_taps(flat, "a", off_x, off_y, 1)) {
      return fail("xime_set_correction_taps failed");
    }
  }
  {
    char* types = xime_get_candidate_types(flat);
    char* history = xime_get_commit_history(flat);
    char* segmentation = xime_get_segmentation(flat);
    if (!types || !history || !segmentation) {
      return fail("session inspection API failed");
    }
    xime_free_string(types);
    xime_free_string(history);
    xime_free_string(segmentation);
  }
  xime_destroy_session(flat);

  XimeSessionId session = api->create_session();
  if (!session || !api->find_session(session)) {
    return fail("create/find session failed");
  }
  if (!api->select_schema(session, "smoke")) {
    return fail("select_schema failed");
  }
  if (!api->set_input(session, "ni")) {
    return fail("set_input failed");
  }

  XimeContext context;
  memset(&context, 0, sizeof(context));
  context.data_size = (int)(sizeof(context) - sizeof(context.data_size));
  if (!api->get_context(session, &context)) {
    return fail("get_context failed");
  }
  if (context.menu.num_candidates < 1 || !context.menu.candidates) {
    return fail("no candidates");
  }
  if (strcmp(context.menu.candidates[0].text, "\xe4\xbd\xa0") != 0) {
    return fail("unexpected first candidate");
  }
  if (!api->free_context(&context)) {
    return fail("free_context failed");
  }

  XimeStatus status;
  memset(&status, 0, sizeof(status));
  status.data_size = (int)(sizeof(status) - sizeof(status.data_size));
  if (!api->get_status(session, &status)) {
    return fail("get_status failed");
  }
  if (!status.is_composing || strcmp(status.schema_id, "smoke") != 0) {
    return fail("unexpected status");
  }
  api->free_status(&status);

  if (!api->destroy_session(session)) {
    return fail("destroy_session failed");
  }
  api->finalize();
  puts("c api smoke ok");
  return 0;
}
