# Проверка чисел UC-04 для макетов 3.3 (вкладка «Частотные»). Запуск: python docs/design/mockups/src/nums.py
import numpy as np
from scipy.optimize import brentq
K=4.07396; T1,T2,T3=1.17,0.73,0.37
def W(w,tau=0.0):
    s=1j*w
    return K*np.exp(-s*tau)/((T1*s+1)*(T2*s+1)*(T3*s+1))
wc=brentq(lambda w: abs(W(w))-1,0.5,3)
ph=lambda w,tau=0: -np.degrees(np.arctan(w*T1)+np.arctan(w*T2)+np.arctan(w*T3)+w*tau)
print("wc",wc,"phi",ph(wc),"gamma",180+ph(wc))
w180=brentq(lambda w: ph(w)+180,1,5); print("w180",w180,"Gm dB",-20*np.log10(abs(W(w180))))
print("Re Im at wc",W(wc).real,W(wc).imag)
print("taucr",np.radians(180+ph(wc))/wc)
for tau in [0,0.1755,0.351,0.5265,0.702]:
    g=180+ph(wc,tau); print("tau",tau,"gamma",g, "W(wc)",W(wc,tau))
print("marks",[wc*i/6 for i in range(1,7)])
# closed-loop roots at tau=0
p=np.polymul(np.polymul([T1,1],[T2,1]),[T3,1]); p[-1]+=K
r=np.roots(p); print("roots",r)
eta=min(-r.real); osc=[x for x in r if abs(x.imag)>1e-9]; mu=max(abs(x.imag/x.real) for x in osc)
print("eta",eta,"mu",mu)
# Phi(0), M closed-loop
ws=np.logspace(-3,2,200000); Phi=W(ws)/(1+W(ws)); i=np.argmax(abs(Phi)); print("Phi0",K/(1+K),"Mmax",abs(Phi[i]),"M",abs(Phi[i])/(K/(1+K)),"wr",ws[i])
print("L0",20*np.log10(K))
print("--- family")
for tau in [0,0.1755,0.351,0.5265,0.702]:
    w180=brentq(lambda w: ph(w,tau)+180,0.3,5)
    print(tau, "w180",w180,"Gm",-20*np.log10(abs(W(w180))),"gamma",180+ph(wc,tau),"phi",ph(wc,tau))

print("--- процесс при A = 0 (сверка; источник чисел макета — оракул 1.5: python -m oracle step ...)")
from scipy import signal
den=np.polyadd(np.polymul(np.polymul([T1,1],[T2,1]),[T3,1]),[K])
tt=np.linspace(0,10,200001); tt,y=signal.step(signal.TransferFunction([K],den),T=tt)
yinf=K/(1+K); i=np.argmax(y); out=np.where(abs(y-yinf)>0.05*yinf)[0]
print("y_inf",yinf,"sigma %",(y[i]/yinf-1)*100,"tmax",tt[i],"tr5",tt[out[-1]+1])
