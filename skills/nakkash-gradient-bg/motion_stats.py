import cv2, numpy as np, sys
for f in sys.argv[1:]:
    cap=cv2.VideoCapture(f); prev=None; mags=[]; dirs=[]; W=None
    while True:
        ok,fr=cap.read()
        if not ok: break
        W=W or fr.shape[1]
        g=cv2.GaussianBlur(cv2.cvtColor(cv2.resize(fr,(240,135)),cv2.COLOR_BGR2GRAY),(5,5),0)
        if prev is not None:
            fl=cv2.calcOpticalFlowFarneback(prev,g,None,0.5,3,15,3,5,1.2,0)
            mags.append(np.linalg.norm(fl,axis=2).mean()*960/240); dirs.append(fl.reshape(-1,2).mean(0))
        prev=g
    m=np.array(mags); d=np.array(dirs)
    sp=np.abs(np.fft.rfft(d[:,0]))**2+np.abs(np.fft.rfft(d[:,1]))**2; fq=np.fft.rfftfreq(len(d),1/30)
    print(f'{f}: speed px/frame@960 {m.mean():.2f} (p5 {np.percentile(m,5):.2f} p95 {np.percentile(m,95):.2f})  share>0.5Hz {sp[fq>0.5].sum()/sp[1:].sum():.2f}  x-reversals {int((np.diff(np.sign(d[:,0]))!=0).sum())}  speed jerk {np.abs(np.diff(m)).mean():.3f}')
