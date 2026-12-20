"""Optical-flow motion of a clip: `python3 motion_stats.py clip.mp4 [more.mp4 ...]`.

Needs OpenCV and numpy (`pip install opencv-python numpy`). Run it on a `grain 0` render. Frames are scaled to
240 px wide, keeping the aspect ratio; speeds are reported in px per frame at 960 px wide.

Prints per clip:
- speed: mean flow magnitude, with its 5th and 95th percentiles. Soft, blurred designs give small numbers:
  look 01 at default motion measures 0.04 (p5 0.02), look r01 0.10 (p5 0.04). A p5 of 0 means things stop.
- share>0.5Hz: how much of the mean drift's energy is faster than 0.5 Hz. Default motion measures 0.15 (look 01)
  and 0.24 (r01), which reads as calm flow; `motion 0, shimmer 1` measures 1.00, which reads as nervous.
- x-reversals: how often the frame's mean horizontal drift changes sign. Orbits reverse twice per turn by nature,
  and at speeds near 0 the sign flips on noise, so read it beside speed, not alone.
- speed jerk: mean change of speed between frames; low is steady.
"""
import cv2, numpy as np, sys
for f in sys.argv[1:]:
    cap=cv2.VideoCapture(f); prev=None; mags=[]; dirs=[]; W=None
    while True:
        ok,fr=cap.read()
        if not ok: break
        W=W or fr.shape[1]
        g=cv2.GaussianBlur(cv2.cvtColor(cv2.resize(fr,(240,max(1,round(240*fr.shape[0]/fr.shape[1])))),cv2.COLOR_BGR2GRAY),(5,5),0)
        if prev is not None:
            fl=cv2.calcOpticalFlowFarneback(prev,g,None,0.5,3,15,3,5,1.2,0)
            mags.append(np.linalg.norm(fl,axis=2).mean()*960/240); dirs.append(fl.reshape(-1,2).mean(0))
        prev=g
    m=np.array(mags); d=np.array(dirs)
    sp=np.abs(np.fft.rfft(d[:,0]))**2+np.abs(np.fft.rfft(d[:,1]))**2; fq=np.fft.rfftfreq(len(d),1/30)
    print(f'{f}: speed px/frame@960 {m.mean():.2f} (p5 {np.percentile(m,5):.2f} p95 {np.percentile(m,95):.2f})  share>0.5Hz {sp[fq>0.5].sum()/sp[1:].sum():.2f}  x-reversals {int((np.diff(np.sign(d[:,0]))!=0).sum())}  speed jerk {np.abs(np.diff(m)).mean():.3f}')
