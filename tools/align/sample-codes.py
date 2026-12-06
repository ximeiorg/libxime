#!/usr/bin/env python3
"""从方案包的码表里随机抽样编码，供「与 librime 对齐」测试使用。

抽样是**可复现**的：固定随机种子，输入相同（同一版本方案包）就得到相同的编码表，
所以基准文件（librime 生成）与测试（libxime 生成）比对的是同一批输入。

用法:
    ./tools/align/sample-codes.py <rime-wubi 目录> [条数] [输出文件]
"""

import random
import re
import sys
from pathlib import Path

SEED = 20220101  # 固定种子：换方案包才需要重新生成基准
DEFAULT_COUNT = 1000


def read_codes(dict_path: Path) -> list[str]:
    """读码表正文段（`...` 之后）的编码列。"""
    codes: list[str] = []
    in_body = False
    for line in dict_path.read_text(encoding="utf-8", errors="ignore").splitlines():
        if not in_body:
            if line.strip() == "...":
                in_body = True
            continue
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) < 2:
            continue
        codes.append(parts[1])
    return codes


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    pkg = Path(sys.argv[1])
    count = int(sys.argv[2]) if len(sys.argv) > 2 else DEFAULT_COUNT
    out = Path(sys.argv[3]) if len(sys.argv) > 3 else Path(__file__).with_name("codes.txt")

    dicts = sorted(pkg.glob("*.dict.yaml"))
    if not dicts:
        print(f"{pkg} 下没有 *.dict.yaml", file=sys.stderr)
        return 1

    pool: set[str] = set()
    for path in dicts:
        for code in read_codes(path):
            # 只要纯字母、长度 1..4 的编码（五笔最长四码），过滤掉带空格/数字的
            if re.fullmatch(r"[a-z]{1,4}", code):
                pool.add(code)

    codes = sorted(pool)
    if len(codes) < count:
        print(f"可选编码只有 {len(codes)} 条，少于要求的 {count}", file=sys.stderr)
        return 1

    # 单字母编码（一级简码）永远纳入：它们只有 26 个，随机抽样很容易漏掉，
    # 而恰恰是这类输入最容易暴露排序/补全差异（例如 `q` → 我）。
    single = [code for code in codes if len(code) == 1]
    pool = [code for code in codes if len(code) > 1]
    random.Random(SEED).shuffle(pool)
    picked = sorted(set(single) | set(pool[: max(0, count - len(single))]))
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text("\n".join(picked) + "\n", encoding="utf-8")
    print(f"已抽样 {len(picked)} 条编码 → {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
