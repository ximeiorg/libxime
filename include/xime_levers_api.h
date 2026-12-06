#ifndef XIME_LEVERS_API_H_
#define XIME_LEVERS_API_H_

#include "xime_api.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct XimeCustomSettings XimeCustomSettings;
typedef struct XimeSwitcherSettings XimeSwitcherSettings;
typedef struct XimeSchemaInfo XimeSchemaInfo;

typedef struct {
  void* ptr;
  size_t i;
} XimeUserDictIterator;

typedef struct xime_levers_api_t {
  int data_size;

  XimeCustomSettings* (*custom_settings_init)(const char* config_id,
                                              const char* generator_id);
  void (*custom_settings_destroy)(XimeCustomSettings* settings);
  XimeBool (*load_settings)(XimeCustomSettings* settings);
  XimeBool (*save_settings)(XimeCustomSettings* settings);
  XimeBool (*customize_bool)(XimeCustomSettings* settings,
                             const char* key,
                             XimeBool value);
  XimeBool (*customize_int)(XimeCustomSettings* settings,
                            const char* key,
                            int value);
  XimeBool (*customize_double)(XimeCustomSettings* settings,
                               const char* key,
                               double value);
  XimeBool (*customize_string)(XimeCustomSettings* settings,
                               const char* key,
                               const char* value);
  XimeBool (*is_first_run)(XimeCustomSettings* settings);
  XimeBool (*settings_is_modified)(XimeCustomSettings* settings);
  XimeBool (*settings_get_config)(XimeCustomSettings* settings,
                                  XimeConfig* config);

  XimeSwitcherSettings* (*switcher_settings_init)(void);
  XimeBool (*get_available_schema_list)(XimeSwitcherSettings* settings,
                                        XimeSchemaList* list);
  XimeBool (*get_selected_schema_list)(XimeSwitcherSettings* settings,
                                       XimeSchemaList* list);
  void (*schema_list_destroy)(XimeSchemaList* list);
  const char* (*get_schema_id)(XimeSchemaInfo* info);
  const char* (*get_schema_name)(XimeSchemaInfo* info);
  const char* (*get_schema_version)(XimeSchemaInfo* info);
  const char* (*get_schema_author)(XimeSchemaInfo* info);
  const char* (*get_schema_description)(XimeSchemaInfo* info);
  const char* (*get_schema_file_path)(XimeSchemaInfo* info);
  XimeBool (*select_schemas)(XimeSwitcherSettings* settings,
                             const char* schema_id_list[],
                             int count);
  const char* (*get_hotkeys)(XimeSwitcherSettings* settings);
  XimeBool (*set_hotkeys)(XimeSwitcherSettings* settings, const char* hotkeys);

  XimeBool (*user_dict_iterator_init)(XimeUserDictIterator* iter);
  void (*user_dict_iterator_destroy)(XimeUserDictIterator* iter);
  const char* (*next_user_dict)(XimeUserDictIterator* iter);
  XimeBool (*backup_user_dict)(const char* dict_name);
  XimeBool (*restore_user_dict)(const char* snapshot_file);
  int (*export_user_dict)(const char* dict_name, const char* text_file);
  int (*import_user_dict)(const char* dict_name, const char* text_file);

  XimeBool (*customize_item)(XimeCustomSettings* settings,
                             const char* key,
                             XimeConfig* value);
} XimeLeversApi;

XimeLeversApi* xime_get_levers_api(void);

#ifdef __cplusplus
}
#endif

#endif
