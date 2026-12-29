#!/usr/bin/env python3
"""文档漂移一致性检查（WP-6，只读 docs/app README/server README）。

- 从 docs/openapi.yaml 解析当前 path / operation 数量（不依赖 PyYAML）；
- 校验 roadmap / server README 中写的 operation 数与 openapi 当前一致；
- 校验已回写的关键事实：G1 图片编辑已移除、主页卡堆可重排、消息页切换在标题栏右上角、
  虚拟联系人隐藏入口、OpenAPI 操作数、server README 0.1.8 说明等；
- 检查禁止出现的旧漂移措辞。
用法：python3 qa/check_doc_drift.py
"""
from __future__ import annotations

import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def read(rel):
    with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
        return f.read()


def parse_openapi():
    text = read("docs/openapi.yaml")
    paths = len(re.findall(r"^  /[^\s:]+:\s*$", text, re.M))
    ops = len(re.findall(r"^    (get|post|put|patch|delete):\s*$", text, re.M))
    return paths, ops


def main() -> int:
    failures = []
    ok = []

    paths, ops = parse_openapi()
    ok.append(f"openapi.yaml: {paths} paths / {ops} operations")

    docs = {
        "spec": read("docs/spec.md"),
        "roadmap": read("docs/roadmap.md"),
        "mochi": read("docs/mochi-components.md"),
        "app": read("app/README.md"),
        "server": read("server/README.md"),
        "walk": read("docs/walkthrough/README.md"),
    }

    # 1) operation 数不得再写死旧值
    if "85 个操作" in docs["roadmap"]:
        failures.append("roadmap.md 仍写 '85 个操作'（应为 docs/openapi.yaml 当前值 %d）" % ops)
    if str(ops) not in docs["roadmap"]:
        failures.append("roadmap.md 未写明当前 OpenAPI operation 数（%d）" % ops)
    if str(paths) not in docs["roadmap"]:
        failures.append("roadmap.md 未写明当前 OpenAPI path 数（%d）" % paths)
    if str(ops) not in docs["server"]:
        failures.append("server/README.md 未写明当前 OpenAPI operation 数（%d）" % ops)

    # 2) G1 图片编辑：已移除，且不再声称已实现
    for key in ("spec", "mochi", "app"):
        if "0.1.6" not in docs[key] or "移除" not in docs[key]:
            failures.append(f"{key} 文档未说明 G1 图片编辑已于 0.1.6 移除")
    for stale in (
        "G1 App 内图片编辑：已实现",
        "自写视觉部分仅限 owner 特批的 **G1 图片编辑 Canvas**",
        "### 8.3 App 内图片编辑（owner 已决策：方案 C",
    ):
        for key, body in docs.items():
            if stale in body:
                failures.append(f"{key} 仍含旧漂移措辞: {stale}")
    # 代码/截图清单层面：有 G1 已移除说明即可；禁止 docs 中声称可进入编辑器
    for key in ("spec", "mochi", "app", "roadmap"):
        if "图片编辑 S15" in docs[key] and "移除" not in docs[key].split("图片编辑 S15", 1)[1][:120]:
            # 允许历史说明中出现 "S15 图片编辑器（0.1.6 已移除）"
            failures.append(f"{key} 仍在实现/交付段落主张图片编辑器 S15")

    # 3) 主页五卡实际形态：卡堆 + 可重排 + 顺序持久化
    for key in ("spec", "mochi", "app"):
        body = docs[key]
        if "卡堆" not in body and "HomeCardDeck" not in body:
            failures.append(f"{key} 未描述主页实际卡堆形态")
    for stale in ("固定 5 张卡片，顺序不可变", "固定 5 张始终可见（含空态），不折叠、不隐藏、不重排"):
        for key, body in docs.items():
            if stale in body:
                failures.append(f"{key} 仍含旧主页漂移措辞: {stale}")

    # 4) 消息页切换：右上角紧凑分段
    for key in ("spec", "mochi", "app"):
        body = docs[key]
        if "右上角" not in body:
            failures.append(f"{key} 未写明消息页切换控件在标题栏右上角")
        if "标题栏下方为 `MochiSegmentedControl`" in body:
            failures.append(f"{key} 仍写标题栏下方切换控件")

    # 5) 虚拟联系人隐藏入口：输入 virtual + 资料页头像五连击 + 4 位口令
    for key in ("spec", "mochi", "app", "roadmap"):
        body = docs[key]
        has_virtual = "virtual" in body
        has_taps = "五连击" in body or "5 次轻点" in body or "5 连击" in body
        if not (has_virtual and has_taps):
            failures.append(f"{key} 未写明虚拟联系人隐藏入口（virtual / 五连击 / 口令）")
    for stale in ("「我的 → 我的虚拟联系人」列表", "我的虚拟联系人（trailing `MochiBadge` 数量）"):
        for key, body in docs.items():
            if stale in body:
                failures.append(f"{key} 仍含旧虚拟入口措辞: {stale}")

    # 6) Elite 门槛已取消（除了说明历史）
    for key in ("spec", "roadmap", "mochi", "server", "app"):
        body = docs[key]
        if "elite_required" in body and "移除" not in body and "取消" not in body:
            failures.append(f"{key} 提及 elite_required 但未说明已取消")
    if "Creator（`is_elite=true`）" in docs["roadmap"]:
        failures.append("roadmap.md 仍以 is_elite=true 定义测试账号")

    # 7) OpenAPI/更新/沙箱/AI 等关键主题出现
    if "/app/latest" not in docs["spec"] or "/app/latest" not in docs["server"]:
        failures.append("spec/server README 缺少软件内更新 /app/latest 说明")
    if "workspace" not in docs["spec"] or "workspace" not in docs["server"]:
        failures.append("spec/server README 缺少沙箱工作区说明")
    if "0.1.8" not in docs["server"]:
        failures.append("server/README.md 缺少 0.1.8 变更说明")
    if "impersonation" not in docs["spec"]:
        failures.append("spec 缺少代发记忆来源说明")

    print("通过项：")
    for item in ok:
        print("  -", item)
    if failures:
        print("\n失败项：")
        for item in failures:
            print("  -", item)
        return 1
    print("\nPASS：文档漂移检查通过（%d paths / %d operations）" % (paths, ops))
    return 0


if __name__ == "__main__":
    sys.exit(main())
