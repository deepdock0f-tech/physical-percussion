import os, numpy as np
from scipy.signal import fftconvolve
def addroom(sr,x):
  g=float(os.environ.get('ROOM','0'))
  if g==0: return x
  from room import ir
  return fftconvolve(x,ir(sr,g,1.0))[:len(x)]
