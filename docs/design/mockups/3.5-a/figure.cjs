// Неподвижная иллюстрация на точках из app/contract/samples.
 // Рамки, деления и выноски заданы художником для этих кадров.
 // Расстановка в продукте и экспорт относятся к ядру.
 const {symbol}=require('./art.cjs')
 const figures={
   nyquist:{x:[-2,-1,0,1,2,3,4],y:[-3,-2,-1,0,1],bounds:[-2.5,4.6,-3.65,1.45]},
   process:{x:[0,2,4,6,8,10,12],y:[0,0.2,0.4,0.6,0.8,1,1.2],bounds:[0,12,0,1.3]},
   poleZero:{x:[-4,-3,-2,-1,0],y:[-1.5,-1,-0.5,0,0.5,1,1.5],bounds:[-4.1,0.6,-1.85,1.85]}
 }
 function figure(m,width,height,wide){
   const {n,t,kind,step,freq,selected,color,answers,analysis}=m
   const cfg=figures[kind]
   const [xmin,xmax,ymin,ymax]=cfg.bounds
   const sx=wide?1.22:1
   const left=44*sx,top=22*sx,w=width-left-(step?47:28)*sx,h=height-top-37*sx
   const fy=h/(ymax-ymin)
   const fx=freq?Math.min(fy,w/(xmax-xmin)):w/(xmax-xmin)
   const x=u=>left+w/2+(u-(xmin+xmax)/2)*fx
   const y=v=>top+h/2-(v-(ymin+ymax)/2)*(freq?fx:fy)
   const text=(a,b,s,align='middle',style='')=>`<text class="${style}" x="${a}" y="${b}" text-anchor="${align}" dominant-baseline="central">${s}</text>`
   const line=(a,b,c,d,cls)=>`<path class="${cls}" d="M${a} ${b}L${c} ${d}"/>`
   const circle=(a,b,r,cls)=>`<circle class="${cls}" cx="${a}" cy="${b}" r="${r}"/>`
   const num=k=>n(String(k).replace('-','−'))
   const axes=[...cfg.x.map(u=>line(x(u),top,x(u),top+h,u?'gridline':'axis')+text(x(u),top+h+15*sx,num(u))),
     ...cfg.y.map(v=>line(left,y(v),left+w,y(v),v?'gridline':'axis')+text(left-9*sx,y(v),num(v),'end'))]
   const xTitle=step?t('t, с','t, s'):analysis?t('Re, 1/с','Re, 1/s'):'Re'
   const yTitle=step?'y(t)':analysis?t('Im, 1/с','Im, 1/s'):'Im'
   axes.push(text(left,top-11*sx,yTitle,'start'),text(left+w+(step?39:16)*sx,top+h+15*sx,xTitle,'end'))
   const main=answers[selected].result.diagrams[0]
   const marks=main.marks
   const under=[],over=[],lines=[]
   function tag(a,b,c,d,label,side='start',cls=''){
     const offset=side==='end'?-1:1
     over.push(`<g class="label ${cls}"><path d="M${a} ${b}L${c-offset*12} ${d}H${c}"/>${text(c+offset*6,d,label,side)}</g>`)
   }
   if(freq){
     under.push(circle(x(0),y(0),fx,'ref'))
     const mark=marks[0]
     under.push(`<path class="arc" d="M${x(-1)} ${y(0)}A${fx} ${fx} 0 0 0 ${x(mark.x)} ${y(mark.y)}"/>`)
     over.push(circle(x(-1),y(0),4.6,'critical'))
     tag(x(-1),y(0),x(-1)-.60*fx,y(0)-.99*fx,'−1 + j0','end','crit')
     tag(x(mark.x),y(mark.y),x(-1)-.73*fx,y(0)+.41*fx,'ω<tspan dy=".28em" font-size="93%">c</tspan><tspan dy="-.28em"> = '+n('1.6714')+'</tspan>','end')
     const first=marks[2]
     tag(x(first.x),y(first.y),x(first.x)+.62*fx,y(first.y)-.35*fx,'ω = '+n('0.27857'))
   } else if(step){
     const [band,level]=main.guides
     under.push(`<rect class="band" x="${left}" y="${y(band.to)}" width="${w}" height="${y(band.from)-y(band.to)}"/>`,
       ...[band.from,band.to,level.y].map(v=>line(left,y(v),left+w,y(v),'ref')))
     const [peak,end]=marks
     tag(x(peak.x),y(peak.y),x(3.59),y(1.06),'y<tspan dy=".28em" font-size="93%">max</tspan><tspan dy="-.28em"> = '+n('0.83308')+'</tspan>')
     tag(x(end.x),y(end.y),x(6.35),y(.32),t('tₚ = ','tₛ = ')+n('4.9975')+' '+t('с','s'))
     over.push(...marks.map(k=>symbol(0,x(k.x),y(k.y))))
   } else {
     for(const k of marks){
       const a=x(k.x),b=y(k.y),pole=k.kind==='pole'
       over.push(`<path class="pole ${pole?'':'root'}" d="${pole?`M${a-5} ${b-5}l10 10m0 -10l-10 10`:`M${a-6} ${b}h12m-6 -6v12`}"/>`)
     }
     const k=marks.find(mark=>mark.kind==='root'&&mark.y>0)
     tag(x(k.x),y(k.y),x(-1.04),y(1.13),n('−0.62073 + j1.4907'),'end')
   }
   if(!analysis) for(const i of [0,1,2,3,4].filter(i=>i!==selected).concat(selected)){
     const a=answers[i],d=a.result.diagrams[0],curve=d.curves[0]
     const xs=a.columns[curve.x],ys=a.columns[curve.y]
     const coords=xs.map((u,j)=>`${x(u)},${y(ys[j])}`).join(' ')
     lines.push(`<polyline points="${coords}" class="trace c${color[i]}"/>`)
     if(freq) lines.push(...d.marks.filter(k=>k.kind==='frequency').map(k=>symbol(color[i],x(k.x),y(k.y))))
     else lines.push(symbol(color[i],x(d.marks[0].x),y(d.marks[0].y)))
   }
   return `<svg width="${width}" height="${height}" xmlns="http://www.w3.org/2000/svg">
   <defs><clipPath id="crop"><rect x="${left}" y="${top}" width="${w}" height="${h}"/></clipPath></defs>
   <rect class="frame" x="${left}" y="${top}" width="${w}" height="${h}"/>
   ${axes.join('')}<g clip-path="url(#crop)">${under.join('')}${lines.join('')}</g>${over.join('')}</svg>`
 }
 module.exports=figure
