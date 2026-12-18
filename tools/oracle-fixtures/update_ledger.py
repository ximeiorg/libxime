#!/usr/bin/env python3
"""根据一次完整差分结果重写已知差异账本（W0.7）。

用法：
  python3 tools/oracle-fixtures/update_ledger.py \
    --diff target/debug/oracle-diff --cases <cases.json> --dir <shared_dir> \
    --trace <oracle-trace.jsonl> --out <known-diffs.json>

账本条目包含复现输入、两端输出、关联工作项和原因；只用于显式登记真实差异，
修复后重新运行完整差分仍会因过期条目失败，必须同步删除。
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path


def classify(case, field):
    name = case["name"]
    schema = case.get("schema", "")
    if schema.startswith("minimal"):
        if schema == "minimal_table":
            return "W2.4", "TableTranslator/码表补全、升级与展开顺序待对齐参考实现"
        if schema == "minimal_affix":
            return "W2.5", "affix 前后缀分段、提示 preedit 与逐键状态待对齐参考实现"
        if schema.startswith("minimal_grammar"):
            if any(k in field for k in ("preedit", "menu.count", "commit", "files")):
                return "W2.3", "Poet/句候选与 grammar 模型接入后的 preedit/候选流待对齐"
            return "W6.3", "真实 .gram 语法 BeamSearch 与上下文权重路径待对齐参考实现"
        if schema == "minimal_predict":
            return "W2.7", "predictor 插件候选、预测链生命周期与通知待对齐参考实现"
        if schema == "minimal_lua":
            return "W3.7", "Lua 翻译/过滤协程、候选字段与引擎同步待对齐参考实现"
        if schema == "minimal_correction":
            return "W4.4", "纠错几何先验、候选通道与过滤接入待对齐参考实现"
        if schema == "minimal_t9":
            if field in ("files",) or "commit_history" in field or field == "notifications":
                return "W7.9", "T9 用户词学习/上屏通知链路待对齐参考实现"
            if "preedit" in field or "comment" in field:
                return "W7.6", "T9Filter 的 preedit/comment 与候选包装待对齐参考实现"
            return "W7.3", "T9 状态机、Buffer、左右选与撤销按键序列待对齐参考实现"
        if name.startswith("min-punct"):
            return "W2.5", "punctuator 标点分段/直接提交与上下文提示待对齐参考实现"
        if field == "files" or name.startswith("min-learn"):
            if field in ("files",):
                return "W4.7", "用户词库学习计数/衰减/事务写入内容待对齐参考实现"
            return "W2.2", "ScriptTranslator 用户词学习后的候选类型、质量与排序待对齐"
        if field in ("notifications", "commit_history.len", "commit_history[0].type", "commit_history[0].text") or "status" in field or field in ("commit", "input", "caret_pos", "options"):
            return "W1.6", "统一通知/提交历史/状态生命周期待对齐参考实现"
        if "sentence" in name or "nihaoshijie" in name:
            return "W2.3", "句候选 Poet 选择、preedit 与 script translator 合并排序待对齐"
        return "W2.2", "ScriptTranslator 的 preedit 切分、补全候选、注释与质量待对齐"
    if schema == "minimal_table":
        return "W2.4", "TableTranslator 码表补全、展开与权重排序待对齐参考实现"
    if schema == "minimal_reverse":
        if field == "files":
            return "W4.7", "用户词库学习写入内容待对齐参考实现"
        return (
            "W4.6",
            "反查查询的前缀扩展命中范围与候选排序待对齐参考实现"
            "（C++ 反查默认走音节图路径只取完整覆盖词，Rust 合并了平铺前缀与音节切分两条路）",
        )
    if schema == "wubi86":
        return "W2.4", "五笔码表补全/排序、用户词与标点交互待对齐参考实现"
    if schema == "t9_pinyin":
        if field == "files" or "commit_history" in field or name.endswith("clear-commit") or field == "notifications":
            return "W7.9", "T9 用户词学习/提交历史/通知待对齐参考实现"
        if "preedit" in field or "comment" in field:
            return "W7.6", "T9Filter preedit/comment 与候选包装待对齐参考实现"
        return "W7.11", "T9 真实词典按键序列/右选/撤销/过滤状态机待对齐参考实现"
    if schema == "wanxiang":
        layer = case.get("layer", "base")
        if layer == "advanced":
            return "W3.9", "万象高级 Lua 脚本（unicode/数字/计算器/反查）兼容待补齐"
        if layer == "common":
            return "W3.9", "万象常用特性（简拼/句候选/简繁/符号/表情 Lua）待对齐"
        return "W3.9", "万象基础方案 Lua 管线与词库候选/preedit 行为待对齐"
    return "W0.7", "尚未分类的已登记差异，须归入具体工作项"


def slug(text):
    value = re.sub(r"[^a-zA-Z0-9]+", "-", text).strip("-").lower()
    return value or "diff"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--diff", required=True)
    parser.add_argument("--cases", required=True)
    parser.add_argument("--dir", required=True)
    parser.add_argument("--trace", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--no-deploy", action="store_true")
    args = parser.parse_args()

    cases = json.loads(Path(args.cases).read_text(encoding="utf-8"))
    by_name = {case["name"]: case for case in cases}
    command = [
        args.diff,
        "--cases",
        args.cases,
        "--dir",
        args.dir,
        "--trace",
        args.trace,
        "--json",
    ]
    if args.no_deploy:
        command.append("--no-deploy")
    proc = subprocess.run(command, capture_output=True, text=True, encoding="utf-8")
    if proc.returncode not in (0, 1):
        sys.stderr.write(proc.stderr)
        return proc.returncode or 2
    diffs, _ = json.JSONDecoder().raw_decode(proc.stdout.lstrip())
    entries = []
    used_ids = set()
    for diff in diffs:
        case = by_name[diff["case"]]
        work_item, reason = classify(case, diff["field"])
        step = diff.get("step")
        base_id = slug(f"{diff['case']}-{step if step is not None else 'case'}-{diff['field']}")
        entry_id = base_id
        suffix = 2
        while entry_id in used_ids:
            entry_id = f"{base_id}-{suffix}"
            suffix += 1
        used_ids.add(entry_id)
        entries.append(
            {
                "id": entry_id,
                "work_item": work_item,
                "case": diff["case"],
                "step": step,
                "field": diff["field"],
                "input": {"schema": case.get("schema", ""), "keys": case.get("keys", [])},
                "cpp": diff["cpp"],
                "rust": diff["rust"],
                "reason": reason,
            }
        )
    ledger = {
        "version": 1,
        "oracle": {
            "librime": "829c13a5",
            "plugins": ["lua", "octagram", "t9", "predict", "correction"],
            "trace_schema": "tools/oracle/oracle.cpp@W0.2",
        },
        "note": "每条必须含复现输入、两端输出与关联工作项；条目消失或出现未登记差异都会失败。",
        "entries": entries,
    }
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(ledger, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"{out}: {len(entries)} entries")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
