"""Find the saved PNG inside a screenshot of the window, pixel for pixel.

compare.py SAVED.png WINDOW.png CELL_W CELL_H COL ROW: exits 0 when the
saved picture appears in the window (the terminal area as drawn on screen)
with every pixel the same, apart from the cursor's cell (COL, ROW; cells
CELL_W x CELL_H pixels): the window draws the cursor, the saved picture
doesn't.
"""
import sys

import numpy as np
from PIL import Image

saved = np.asarray(Image.open(sys.argv[1]).convert("RGB")).astype(np.int16)
shot = np.asarray(Image.open(sys.argv[2]).convert("RGB")).astype(np.int16)
cell_w, cell_h, cur_col, cur_row = map(int, sys.argv[3:7])
cursor = (cur_col * cell_w, cur_row * cell_h, cell_w, cell_h)
h, w, _ = saved.shape
H, W, _ = shot.shape
if h > H or w > W:
    sys.exit(f"saved {w}x{h} is bigger than the window {W}x{H}")

# Anchor on the saved picture's busiest row: keep the places in the window
# where that whole row matches (to within 2 levels a channel: the window's
# colours can be a level off), then compare the whole area at each.
from numpy.lib.stride_tricks import sliding_window_view

r = max(range(h), key=lambda i: len(np.unique(saved[i], axis=0)))
row = saved[r]
best = (0.0, None, None, False)
for y in range(r, H - h + r + 1):
    line = shot[y]
    xs = np.flatnonzero(np.abs(line[: W - w + 1] - row[0]).max(axis=1) <= 2)
    if len(xs) == 0:
        continue
    windows = sliding_window_view(line, (w, 3))[:, 0]  # (W-w+1, w, 3)
    for x in xs[(np.abs(windows[xs] - row).max(axis=(1, 2)) <= 2)]:
        top = y - r
        diff = np.abs(shot[top : top + h, x : x + w] - saved).max(axis=2) > 2
        cx, cy, cw, ch = cursor
        cursor_diff = bool(diff[cy : cy + ch, cx : cx + cw].any())
        diff[cy : cy + ch, cx : cx + cw] = False
        same = 1 - float(diff.mean())
        if same > best[0]:
            ys, xs2 = np.nonzero(diff)
            box = None if len(xs2) == 0 else (int(xs2.min()), int(ys.min()), int(xs2.max() - xs2.min() + 1), int(ys.max() - ys.min() + 1))
            best = (same, (int(x), top), box, cursor_diff)
same, where, box, cursor_diff = best
if where is None:
    sys.exit(f"saved {w}x{h}: not found in the window")
if box is None:
    extra = " (apart from the cursor)" if cursor_diff else ""
    print(f"saved {w}x{h} matches the window at {where[0]},{where[1]}{extra}")
    sys.exit(0)
sys.exit(f"saved {w}x{h}: {same:.4%} the same at {where}; differences span {box}")
