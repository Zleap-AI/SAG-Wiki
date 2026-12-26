---
name: markdown-writing
description: 根据资料撰写、整理 Markdown 文档，或将上一轮回答连同引用和配图保存为笔记。
---

# Markdown 写作

- 使用用户的语言和 Markdown 排版。默认在对话中给出正文。用户要求保存时用 write，修改原件时先 read 再 edit。工具不可用时说明未保存。
- 原样保存上一轮回答，传 source="previous" 并省略 content。删减、整理或改写上轮回答，传 source="rewrite" 和改写后的完整 content，沿用上轮实际引用的编号。
- 使用本轮资料时传 source="current"。把原始 [编号] 放在对应段落或表格内。应用自动核对来源、插入原图并生成来源列表，不要自行生成图片链接或来源列表。无图版传 include_images=false。
- 逐字写入或无来源的内容用 source="none"。编辑已有笔记时保留原有文件头、来源和图片链接。
