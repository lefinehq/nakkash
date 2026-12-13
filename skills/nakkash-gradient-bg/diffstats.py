import cv2, numpy as np, sys
for f in sys.argv[1:]:
    cap=cv2.VideoCapture(f); fr=[]
    while True:
        ok,x=cap.read()
        if not ok: break
        fr.append(cv2.cvtColor(cv2.resize(x,(240,135)),cv2.COLOR_BGR2GRAY).astype(float))
    fr=np.array(fr)
    d1=np.abs(np.diff(fr,axis=0)).mean(axis=(1,2)); d30=np.abs(fr[30:]-fr[:-30]).mean(axis=(1,2))
    # jitter = how much 1-frame change exceeds what a smooth path would give (d30/30)
    print(f'{f}: 1-frame {d1.mean():.3f}  1-second {d30.mean():.2f}  smoothness ratio d1*30/d30 {d1.mean()*30/d30.mean():.2f}  loop seam {np.abs(fr[-1]-fr[0]).mean():.3f}')
