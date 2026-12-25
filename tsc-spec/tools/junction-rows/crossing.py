import cint
from cint import S
A3=1000
names={0:"h",1:"r1",2:"g",3:"e",4:"o",5:"k5",6:"k6",7:"k7",8:"k8",9:"k9",10:"k10",11:"k11",12:"k12",13:"K",14:"k14",23:"s23",24:"s24",25:"s25",26:"s26",27:"s27",28:"s28",29:"w"}
nom={0:0.7175,1:0.6475,2:1.5,3:0.25,4:0.1,5:0,6:0,7:0,8:0,9:0,10:0,11:0,12:3.0,13:2.0,14:0.0488,29:0.07}
nom2={5:3.0,6:4.5,7:2.0,8:3.5,9:0.5,10:0.2}
mem={}
for k in range(0,31):
    if 15<=k<=22: v=S(1e8,"LIM%d"%k)
    elif k==30: v=-1
    elif k in (5,6,7,8,9,10): v=S(nom2[k],names[k])
    else: v=S(nom.get(k,1.0),names.get(k,"k%d"%k))
    mem[A3+8+4*k]=v
it=cint.run("raw_0x180A41FC0.c","x",{"profile":"profile","a2":"a2","a3":A3},mem)
print(it.log[:5])
import json
out=[]
for i,r in enumerate(it.rows,1):
    st=r['start']; 
    out.append(dict(n=i,prof=r['prof'],d0=r['d0'].c if hasattr(r['d0'],'c') else r['d0'],d1=r['d1'].c if hasattr(r['d1'],'c') else r['d1'],lat0=r['lat0'].c,dlat=r['dlat'].c if hasattr(r['dlat'],'c') else r['dlat'],en=r['en'],plane=(None if not st else [st.kind,st.cid,st.neg])))
json.dump(dict(rows=out,xings={k:[v[0],v[1].c,v[2],v[3].c,v[4]] for k,v in it.xings.items()}),open('rows41.json','w'),indent=0)
