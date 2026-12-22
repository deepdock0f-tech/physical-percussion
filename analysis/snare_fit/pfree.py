import sys, json, numpy as np
sys.path.insert(0,'/home/user/physical-percussion/analysis')
import sd_unbaffled as U
from scipy.special import jv
d=json.load(open('/home/user/physical-percussion/analysis/sd_modes.json'))
size=sys.argv[1]; fmax=float(sys.argv[2])
sz=[s for s in d['sizes'] if s['name']==size][0]; a,L=sz['radius'],sz['depth']
th=np.linspace(0,np.pi,181)[1:-1]; w=np.sin(th)*(th[1]-th[0])
up=th<np.pi/2
out=[]
for md in sz['modes']:
    if md['f']>fmax: continue
    m=md['m']; k=2*np.pi*md['f']/U.C
    vb,vc=U.shape(md,'cb',m,a),U.shape(md,'cc',m,a)
    pf,res=U.far_free(m,k,a,L,vb,vc,th)
    # each head into its own half space (the table's loss): batter toward theta<90, snare head toward theta>90
    r=(np.arange(400)+0.5)/400*a; dr=a/400
    H=lambda v,t: (2*np.pi*(-1j)**m/(4*np.pi))*2*(v(r)[None,:]*jv(m,k*r[None,:]*np.sin(t)[:,None])*r).sum(1)*dr*k
    tb=th[up]; Pb=np.sum(np.abs(H(vb,tb))**2*w[up])+np.sum(np.abs(H(vc,tb))**2*w[up])
    Pf=np.sum(np.abs(pf)**2*w)
    out.append(dict(m=m,f=md['f'],ratio=float(Pf/Pb),res=float(res),gamma=md['gamma_rad']))
json.dump(out,open(f'/tmp/pfree_{size}.json','w'))
for o in out[:60]: print(f"m{o['m']} {o['f']:6.0f} Hz P_free/P_baff {10*np.log10(o['ratio']):+6.1f} dB  T60 baff {6.91/max(o['gamma'],1e-9):6.2f} -> free {6.91/max(o['gamma']*o['ratio'],1e-9):6.2f}  res {o['res']:.0e}")
