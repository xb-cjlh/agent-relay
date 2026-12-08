#!/usr/bin/env python3
"""Rewrite an HTML file once per second to exercise real preview updates."""
import argparse
from datetime import datetime
import os
from pathlib import Path
import time


def document(version, timestamp):
    sections = ''.join(f'''<section id="section-{i}"><h2>阅读位置 {i:02d}</h2>
<p>这一段应留在原处。文件每秒更新，请观察时间变化时是否闪屏或回到顶部。</p>
<p>本次文件写入：<strong>{timestamp}</strong> · 版本 {version}</p>
<details id="details-{i}"><summary>展开后观察更新</summary><p>展开状态应当保留。</p></details></section>''' for i in range(1, 21))
    return f'''<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>Relay 每秒更新测试</title>
<style>
*{{box-sizing:border-box}}body{{margin:0;background:#f4f3ef;color:#242b31;font:16px/1.7 system-ui,sans-serif}}
header{{position:sticky;top:0;z-index:2;background:#fffef9;border-bottom:1px solid #ddd8cf;padding:12px 24px}}
header strong{{color:#126d65}}main{{max-width:780px;margin:auto;padding:24px}}h1{{font-size:26px}}h2{{font-size:20px}}
section,.controls{{padding:20px 24px;margin-bottom:24px;background:white;border:1px solid #e3dfd6;border-radius:12px}}
input[type=text]{{display:block;width:100%;padding:10px;font:inherit;margin:10px 0}}#nested{{height:130px;overflow:auto;border:1px solid #ddd;padding:12px}}
details{{padding:10px 0}}small{{color:#697279}}label{{display:block}}
</style></head><body>
<header><strong>磁盘文件写入时间：{timestamp}</strong><br><small>文件版本 {version} · 脚本初始化版本 <span id="runtime-version"></span></small></header>
<main><h1>每秒更新测试</h1><p>请向下滚动、输入文字、展开条目，然后观察更新。此页面没有计时器；显示的变化全部来自磁盘文件被重新写入。</p>
<div class="controls"><label>输入内容应保留<input id="draft" type="text" placeholder="在这里输入任意文字"></label>
<label><input id="check" type="checkbox"> 勾选状态应保留</label>
<p>也可滚动这个小窗口：</p><div id="nested">{''.join('<p>内部滚动位置 '+str(i)+'</p>' for i in range(1, 21))}</div></div>
{sections}<p>到达底部后也应停留在这里，顶部时间仍每秒更新。</p></main>
<script>const fileVersion={version};document.getElementById('runtime-version').textContent=fileVersion;</script>
</body></html>'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=Path('.local/live-preview/preview.html'))
    parser.add_argument('--duration', type=int, default=3600, help='seconds to keep writing (default: one hour)')
    args = parser.parse_args()
    if args.duration <= 0:
        parser.error('--duration must be positive')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    end = time.monotonic() + args.duration
    version = 0
    print(f'Writing {args.output.resolve()} every second for {args.duration}s; PID {os.getpid()}', flush=True)
    while time.monotonic() < end:
        timestamp = datetime.now().astimezone().isoformat(timespec='seconds')
        pending = args.output.with_suffix('.pending')
        pending.write_text(document(version, timestamp), encoding='utf-8')
        pending.replace(args.output)
        version += 1
        time.sleep(1)
    print('Finished; the final file is retained.', flush=True)


if __name__ == '__main__':
    main()
