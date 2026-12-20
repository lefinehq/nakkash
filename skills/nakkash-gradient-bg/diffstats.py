"""How much a clip changes, and how smoothly: `python3 diffstats.py clip.mp4 [more.mp4 ...]`.

Needs OpenCV and numpy (`pip install opencv-python numpy`). Run it on a `grain 0` render: grain changes every
pixel every frame and swamps the numbers. Frames are scaled to 240 px wide, keeping the aspect ratio.

Prints per clip:
- 1-frame: mean grey-level change between neighbouring frames (0-255 scale);
- 1-second: mean change between frames 30 apart;
- smoothness ratio: 1-frame x 30 / 1-second. About 1-2 is steady flow; much higher is jitter (a wiggle that comes
  back before it goes anywhere);
- loop seam: change from the last frame to the first. Use PNG frames for the real seam check (see SKILL.md); the
  encoder's keyframe adds its own difference here.
"""
import cv2, numpy as np, sys
for f in sys.argv[1:]:
    cap=cv2.VideoCapture(f); fr=[]
    while True:
        ok,x=cap.read()
        if not ok: break
        fr.append(cv2.cvtColor(cv2.resize(x,(240,max(1,round(240*x.shape[0]/x.shape[1])))),cv2.COLOR_BGR2GRAY).astype(float))
    fr=np.array(fr)
    d1=np.abs(np.diff(fr,axis=0)).mean(axis=(1,2)); d30=np.abs(fr[30:]-fr[:-30]).mean(axis=(1,2))
    # jitter = how much 1-frame change exceeds what a smooth path would give (d30/30)
    print(f'{f}: 1-frame {d1.mean():.3f}  1-second {d30.mean():.2f}  smoothness ratio d1*30/d30 {d1.mean()*30/d30.mean():.2f}  loop seam {np.abs(fr[-1]-fr[0]).mean():.3f}')
