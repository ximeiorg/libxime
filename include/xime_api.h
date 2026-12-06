#ifndef XIME_API_H_
#define XIME_API_H_

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef __cplusplus
extern "C" {
#endif

/* -------------------------------------------------------------------------
 * Versioned C API
 *
 * The layout and call order intentionally mirror librime's rime_api.h so a
 * C/C++ client can be ported by replacing the Rime prefix with Xime.  All
 * names visible to clients are Xime names; the upstream Rime disk formats and
 * attribution remain untouched.
 * ---------------------------------------------------------------------- */

typedef uintptr_t XimeSessionId;
typedef int XimeBool;

#ifndef XimeFalse
#define XimeFalse 0
#endif
#ifndef XimeTrue
#define XimeTrue 1
#endif

#define XIME_STRUCT_INIT(Type, var) \
  ((var).data_size = (int)(sizeof(Type) - sizeof((var).data_size)))
#define XIME_STRUCT_HAS_MEMBER(var, member)           \
  ((int)(sizeof((var).data_size) + (var).data_size) > \
   (char*)&member - (char*)&var)
#define XIME_STRUCT_CLEAR(var) \
  memset((char*)&(var) + sizeof((var).data_size), 0, (var).data_size)
#define XIME_API_AVAILABLE(api, func) \
  (XIME_STRUCT_HAS_MEMBER(*(api), (api)->func) && (api)->func)

#ifdef __cplusplus
#define XIME_STRUCT(Type, var) \
  Type var = {};               \
  XIME_STRUCT_INIT(Type, var);
#else
#define XIME_STRUCT(Type, var) \
  Type var = {0};              \
  XIME_STRUCT_INIT(Type, var);
#endif

typedef struct xime_traits_t {
  int data_size;
  const char* shared_data_dir;
  const char* user_data_dir;
  const char* distribution_name;
  const char* distribution_code_name;
  const char* distribution_version;
  const char* app_name;
  const char** modules;
  int min_log_level;
  const char* log_dir;
  const char* prebuilt_data_dir;
  const char* staging_dir;
} XimeTraits;

typedef struct {
  int length;
  int cursor_pos;
  int sel_start;
  int sel_end;
  char* preedit;
} XimeComposition;

typedef struct xime_candidate_t {
  char* text;
  char* comment;
  void* reserved;
} XimeCandidate;

typedef struct {
  int page_size;
  int page_no;
  XimeBool is_last_page;
  int highlighted_candidate_index;
  int num_candidates;
  XimeCandidate* candidates;
  char* select_keys;
} XimeMenu;

typedef struct xime_commit_t {
  int data_size;
  char* text;
} XimeCommit;

typedef struct xime_context_t {
  int data_size;
  XimeComposition composition;
  XimeMenu menu;
  char* commit_text_preview;
  char** select_labels;
} XimeContext;

typedef struct xime_candidate_preview_t {
  int data_size;
  char* text_before_selection;
  char* selected_text;
  char* text_after_selection;
} XimeCandidatePreview;

typedef struct xime_status_t {
  int data_size;
  char* schema_id;
  char* schema_name;
  XimeBool is_disabled;
  XimeBool is_composing;
  XimeBool is_ascii_mode;
  XimeBool is_full_shape;
  XimeBool is_simplified;
  XimeBool is_traditional;
  XimeBool is_ascii_punct;
} XimeStatus;

typedef struct xime_candidate_list_iterator_t {
  void* ptr;
  int index;
  XimeCandidate candidate;
} XimeCandidateListIterator;

typedef struct xime_config_t {
  void* ptr;
} XimeConfig;

typedef struct xime_config_iterator_t {
  void* list;
  void* map;
  int index;
  const char* key;
  const char* path;
} XimeConfigIterator;

typedef struct xime_schema_list_item_t {
  char* schema_id;
  char* name;
  void* reserved;
} XimeSchemaListItem;

typedef struct xime_schema_list_t {
  size_t size;
  XimeSchemaListItem* list;
} XimeSchemaList;

typedef struct xime_string_slice_t {
  const char* str;
  size_t length;
} XimeStringSlice;

typedef void (*XimeNotificationHandler)(void* context_object,
                                       XimeSessionId session_id,
                                       const char* message_type,
                                       const char* message_value);

/* The table.  Unsupported optional members are NULL; use
 * XIME_API_AVAILABLE(api, member) before calling. */
typedef struct xime_api_t {
  int data_size;

  void (*setup)(XimeTraits* traits);
  void (*set_notification_handler)(XimeNotificationHandler handler,
                                   void* context_object);
  void (*initialize)(XimeTraits* traits);
  void (*finalize)(void);
  XimeBool (*start_maintenance)(XimeBool full_check);
  XimeBool (*is_maintenance_mode)(void);
  void (*join_maintenance_thread)(void);

  void (*deployer_initialize)(XimeTraits* traits);
  XimeBool (*prebuild)(void);
  XimeBool (*deploy)(void);
  XimeBool (*deploy_schema)(const char* schema_file);
  XimeBool (*deploy_config_file)(const char* file_name, const char* version_key);
  XimeBool (*sync_user_data)(void);

  XimeSessionId (*create_session)(void);
  XimeBool (*find_session)(XimeSessionId session_id);
  XimeBool (*destroy_session)(XimeSessionId session_id);
  void (*cleanup_stale_sessions)(void);
  void (*cleanup_all_sessions)(void);

  XimeBool (*process_key)(XimeSessionId session_id, int keycode, int mask);
  XimeBool (*commit_composition)(XimeSessionId session_id);
  void (*clear_composition)(XimeSessionId session_id);

  XimeBool (*get_commit)(XimeSessionId session_id, XimeCommit* commit);
  XimeBool (*free_commit)(XimeCommit* commit);
  XimeBool (*get_context)(XimeSessionId session_id, XimeContext* context);
  XimeBool (*free_context)(XimeContext* context);
  XimeBool (*get_status)(XimeSessionId session_id, XimeStatus* status);
  XimeBool (*free_status)(XimeStatus* status);

  void (*set_option)(XimeSessionId session_id, const char* option, XimeBool value);
  XimeBool (*get_option)(XimeSessionId session_id, const char* option);

  void (*set_property)(XimeSessionId session_id, const char* prop, const char* value);
  XimeBool (*get_property)(XimeSessionId session_id, const char* prop,
                           char* value, size_t buffer_size);

  XimeBool (*get_schema_list)(XimeSchemaList* schema_list);
  void (*free_schema_list)(XimeSchemaList* schema_list);

  XimeBool (*get_current_schema)(XimeSessionId session_id, char* schema_id,
                                 size_t buffer_size);
  XimeBool (*select_schema)(XimeSessionId session_id, const char* schema_id);

  XimeBool (*schema_open)(const char* schema_id, XimeConfig* config);
  XimeBool (*config_open)(const char* config_id, XimeConfig* config);
  XimeBool (*config_close)(XimeConfig* config);
  XimeBool (*config_get_bool)(XimeConfig* config, const char* key, XimeBool* value);
  XimeBool (*config_get_int)(XimeConfig* config, const char* key, int* value);
  XimeBool (*config_get_double)(XimeConfig* config, const char* key, double* value);
  XimeBool (*config_get_string)(XimeConfig* config, const char* key,
                                char* value, size_t buffer_size);
  const char* (*config_get_cstring)(XimeConfig* config, const char* key);
  XimeBool (*config_update_signature)(XimeConfig* config, const char* signer);
  XimeBool (*config_begin_map)(XimeConfigIterator* iterator, XimeConfig* config,
                               const char* key);
  XimeBool (*config_next)(XimeConfigIterator* iterator);
  void (*config_end)(XimeConfigIterator* iterator);

  XimeBool (*simulate_key_sequence)(XimeSessionId session_id,
                                    const char* key_sequence);

  XimeBool (*register_module)(void* module);
  void* (*find_module)(const char* module_name);
  XimeBool (*run_task)(const char* task_name);

  const char* (*get_shared_data_dir)(void);
  const char* (*get_user_data_dir)(void);
  const char* (*get_sync_dir)(void);
  const char* (*get_user_id)(void);
  void (*get_user_data_sync_dir)(char* dir, size_t buffer_size);
  XimeBool (*config_init)(XimeConfig* config);
  XimeBool (*config_load_string)(XimeConfig* config, const char* yaml);

  XimeBool (*config_set_bool)(XimeConfig* config, const char* key, XimeBool value);
  XimeBool (*config_set_int)(XimeConfig* config, const char* key, int value);
  XimeBool (*config_set_double)(XimeConfig* config, const char* key, double value);
  XimeBool (*config_set_string)(XimeConfig* config, const char* key,
                                const char* value);

  XimeBool (*config_get_item)(XimeConfig* config, const char* key, XimeConfig* value);
  XimeBool (*config_set_item)(XimeConfig* config, const char* key, XimeConfig* value);
  XimeBool (*config_clear)(XimeConfig* config, const char* key);
  XimeBool (*config_create_list)(XimeConfig* config, const char* key);
  XimeBool (*config_create_map)(XimeConfig* config, const char* key);
  size_t (*config_list_size)(XimeConfig* config, const char* key);
  XimeBool (*config_begin_list)(XimeConfigIterator* iterator, XimeConfig* config,
                                const char* key);

  const char* (*get_input)(XimeSessionId session_id);
  size_t (*get_caret_pos)(XimeSessionId session_id);
  XimeBool (*select_candidate)(XimeSessionId session_id, size_t index);
  const char* (*get_version)(void);
  void (*set_caret_pos)(XimeSessionId session_id, size_t caret_pos);
  XimeBool (*select_candidate_on_current_page)(XimeSessionId session_id, size_t index);
  XimeBool (*candidate_list_begin)(XimeSessionId session_id,
                                   XimeCandidateListIterator* iterator);
  XimeBool (*candidate_list_next)(XimeCandidateListIterator* iterator);
  void (*candidate_list_end)(XimeCandidateListIterator* iterator);
  XimeBool (*user_config_open)(const char* config_id, XimeConfig* config);
  XimeBool (*candidate_list_from_index)(XimeSessionId session_id,
                                        XimeCandidateListIterator* iterator,
                                        int index);
  const char* (*get_prebuilt_data_dir)(void);
  const char* (*get_staging_dir)(void);
  /* 兼容 librime-proto 的占位字段；未启用 proto 插件时为空。 */
  void (*commit_proto)(XimeSessionId session_id, void* commit_builder);
  void (*context_proto)(XimeSessionId session_id, void* context_builder);
  void (*status_proto)(XimeSessionId session_id, void* status_builder);
  const char* (*get_state_label)(XimeSessionId session_id, const char* option_name,
                                 XimeBool state);
  XimeBool (*delete_candidate)(XimeSessionId session_id, size_t index);
  XimeBool (*delete_candidate_on_current_page)(XimeSessionId session_id, size_t index);
  XimeStringSlice (*get_state_label_abbreviated)(XimeSessionId session_id,
                                                const char* option_name,
                                                XimeBool state,
                                                XimeBool abbreviated);
  XimeBool (*set_input)(XimeSessionId session_id, const char* input);
  void (*get_shared_data_dir_s)(char* dir, size_t buffer_size);
  void (*get_user_data_dir_s)(char* dir, size_t buffer_size);
  void (*get_prebuilt_data_dir_s)(char* dir, size_t buffer_size);
  void (*get_staging_dir_s)(char* dir, size_t buffer_size);
  void (*get_sync_dir_s)(char* dir, size_t buffer_size);
  XimeBool (*highlight_candidate)(XimeSessionId session_id, size_t index);
  XimeBool (*highlight_candidate_on_current_page)(XimeSessionId session_id, size_t index);
  XimeBool (*change_page)(XimeSessionId session_id, XimeBool backward);
  XimeBool (*get_candidate_preview)(XimeSessionId session_id,
                                    XimeCandidatePreview* preview);
  XimeBool (*free_candidate_preview)(XimeCandidatePreview* preview);
} XimeApi;

/*! Acquire the versioned API table. */
XimeApi* xime_get_api(void);

/* -------------------------------------------------------------------------
 * Thin flat ABI retained for the existing Android/JNI and tests.
 * ---------------------------------------------------------------------- */

typedef struct XimeSession XimeSession;

const char* xime_get_version(void);
bool xime_initialize(const char* user_data_dir, const char* shared_data_dir);
bool xime_deploy(void);
bool xime_deploy_schema(const char* schema_id);
bool xime_sync_user_data(void);
char* xime_get_available_schemas(void);
char* xime_get_user_config_string(const char* key);
bool xime_set_user_config_string(const char* key, const char* value);
int xime_get_user_config_bool(const char* key);
char* xime_read_user_dict_text(const char* name);
int xime_export_user_dict(const char* name, const char* path);
int xime_import_user_dict(const char* name, const char* path);
bool xime_sync_user_dict(const char* name, const char* path);
size_t xime_load_user_dict(const char* name, const char* path);
char* xime_get_schema_string(const char* schema_id, const char* key);
char* xime_get_schema_list(const char* schema_id, const char* key);
bool xime_switch_schema(XimeSession* session, const char* schema_id);
XimeSession* xime_create_session(void);
bool xime_destroy_session(XimeSession* session);
bool xime_set_input(XimeSession* session, const char* input);
size_t xime_get_candidate_count(XimeSession* session);
size_t xime_get_page_candidate_count(XimeSession* session);
char* xime_get_candidate(XimeSession* session, size_t index);
bool xime_select_candidate(XimeSession* session, size_t index);
bool xime_delete_candidate(XimeSession* session, size_t index);
bool xime_delete_page_candidate(XimeSession* session, size_t index);
char* xime_get_candidate_comment(XimeSession* session, size_t index);
char* xime_get_page_candidate(XimeSession* session, size_t index);
char* xime_get_committed_text(XimeSession* session);
char* xime_get_segmentation(XimeSession* session);
char* xime_get_commit_history(XimeSession* session);
char* xime_get_candidate_types(XimeSession* session);
bool xime_set_correction_taps(XimeSession* session, const char* letters,
                              const float* off_x, const float* off_y, int n);
char* xime_get_input(XimeSession* session);
char* xime_lookup_bulk(XimeSession* session, const char* input);
bool xime_process_key(XimeSession* session, unsigned int keycode, int modifier);
char* xime_commit(XimeSession* session);
bool xime_get_has_menu(XimeSession* session);
char* xime_get_schema_id(XimeSession* session);
char* xime_get_schema_name(XimeSession* session);
void xime_set_option(const char* name, bool value);
bool xime_get_option(const char* name);
bool xime_page_down(XimeSession* session);
bool xime_page_up(XimeSession* session);
bool xime_set_page_size(XimeSession* session, size_t page_size);
bool xime_validate_config_file(const char* path);
void xime_free_string(char* text);

/* ---- correction plugin side channel (upstream-compatible names) ---- */
typedef struct XimeTapInfo {
  char letter;
  float off_x;
  float off_y;
  unsigned char has_offset;
} XimeTapInfo;

void correction_set_taps(const char* letters, const float* off_x,
                         const float* off_y, int n);
void correction_set_enabled(int enabled);
void correction_clear_taps(void);
void correction_set_model_paths(const char* channel_path,
                                const char* code_table_path);
void correction_set_channel_params(float sigma_x, float sigma_y);
void correction_set_log_file(const char* path);

#ifdef __cplusplus
}
#endif

#endif  /* XIME_API_H_ */
