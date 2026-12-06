#include <cstdio>
#include <cstring>
#include <string>
#include <vector>
#include <algorithm>
#include "src/rime/key_table.cc"
int main(int argc, char** argv) {
  FILE* out = fopen(argv[1], "w");
  fprintf(out, "// Generated from librime src/rime/key_table.cc by keygen.cc. Do not edit.\n\n");
  // name -> code, preserving keys_by_keyval order
  fprintf(out, "pub static NAME_TO_CODE: &[(&str, u32)] = &[\n");
  std::vector<std::pair<std::string,unsigned>> names;
  for (const key_entry* p = keys_by_keyval; p->keyval != XK_VoidSymbol; ++p)
    names.emplace_back(key_names + p->offset, p->keyval);
  // dedupe by name (first wins), then sort by name
  std::vector<std::pair<std::string,unsigned>> uniq;
  for (auto& n : names) {
    bool found = false;
    for (auto& u : uniq) if (u.first == n.first) { found = true; break; }
    if (!found) uniq.push_back(n);
  }
  std::sort(uniq.begin(), uniq.end(), [](auto&a, auto&b){return a.first < b.first;});
  for (auto& n : uniq) fprintf(out, "    (%s, 0x%x),\n", ("\"" + n.first + "\"").c_str(), n.second);
  fprintf(out, "];\n\n");

  // code -> name, preserve keys_by_name order (first wins), then sort by code
  fprintf(out, "pub static CODE_TO_NAME: &[(u32, &str)] = &[\n");
  std::vector<std::pair<unsigned,std::string>> codes;
  const size_t n = sizeof(keys_by_name) / sizeof(key_entry);
  for (size_t i = 0; i < n; ++i) {
    const key_entry* p = &keys_by_name[i];
    bool found = false;
    for (auto& c : codes) if (c.first == p->keyval) { found = true; break; }
    if (!found) codes.emplace_back(p->keyval, key_names + p->offset);
  }
  std::sort(codes.begin(), codes.end(), [](auto&a, auto&b){return a.first < b.first;});
  for (auto& c : codes) fprintf(out, "    (0x%x, \"%s\"),\n", c.first, c.second.c_str());
  fprintf(out, "];\n");
  fclose(out);
  return 0;
}
