// Проекция готовых точек образца. В макете нет расчёта системы.
function draw(box,kind,rows,active){
  const width=box.clientWidth,height=box.clientHeight
  const step=kind==='process',poles=kind==='poleZero'
  const delayed=step&&rows.some(r=>r.v.id===4)
  const long=step&&S.fullTime&&current().id===5
  const shortTime=step&&current().id===4
  const [x0,x1,y0,y1,xt,yt]=step?
    [0,shortTime?10:long?40:12,delayed?-3:0,delayed?4:1.3,shortTime?[0,2,4,6,8,10]:long?[0,10,20,30,40]:[0,2,4,6,8,10,12],delayed?[-3,-2,-1,0,1,2,3,4]:[0,.2,.4,.6,.8,1,1.2]]:
    poles?[-4.5,1,-2,2,[-4,-3,-2,-1,0,1],[-2,-1,0,1,2]]:
    [-2.5,4.6,-3.65,1.45,[-2,-1,0,1,2,3,4],[-3,-2,-1,0,1]]
  const family=!poles&&S.family
  const l=41,t=20,w=width-l-(family?106:step?40:25),h=height-t-30
  if(w<80||h<50)return
  const scale=Math.min(w/(x1-x0),h/(y1-y0))
  const x=a=>l+w/2+(a-(x0+x1)/2)*(step?w/(x1-x0):scale)
  const y=b=>t+h/2-(b-(y0+y1)/2)*(step?h/(y1-y0):scale)
  const line=(a,b,c,d,cls)=>`<path class="${cls}" d="M${a} ${b}L${c} ${d}"/>`
  const dot=(a,b,r,cls)=>`<circle class="${cls}" cx="${a}" cy="${b}" r="${r}"/>`
  const text=(a,b,s,align='middle',cls='')=>`<text class="${cls}" x="${a}" y="${b}" text-anchor="${align}" dominant-baseline="central">${s}</text>`
  let grid='',under='',traces='',front=''
  for(const u of xt)grid+=(u&&!S.grid?'':line(x(u),t,x(u),t+h,u?'grid':'axis'))+text(x(u),t+h+15,num(u))
  for(const v of yt)grid+=(v&&!S.grid?'':line(l,y(v),l+w,y(v),v?'grid':'axis'))+text(l-8,y(v),num(v),'end')
  grid+=text(l,10,step?'y(t)':'Im','start')+text(l+w+(step?35:20),t+h+15,step?'t, '+tr('unit.s'):'Re','end')
  const d=active.v[kind],m=d.metrics
  if(poles){
    for(const k of d.marks){
      const a=x(k.x),b=y(k.y)
      front+=k.kind==='pole'?line(a-5,b-5,a+5,b+5,'pole')+line(a+5,b-5,a-5,b+5,'pole'):
        dot(a,b,5,'root')
    }
  }else if(!step){
    if(S.circle)under+=dot(x(0),y(0),scale,'ref')
    front+=dot(x(-1),y(0),4.6,'critical')
    const mark=d.marks[0]
    if(S.marks&&mark)front+=`<path class="arc" d="M${x(-1)} ${y(0)}A${scale} ${scale} 0 0 ${mark.y>0?1:0} ${x(mark.x)} ${y(mark.y)}"/>`
  }else{
    for(const g of d.guides){
      if(g.kind==='band')under+=`<rect class="band" x="${l}" y="${y(g.to)}" width="${w}" height="${y(g.from)-y(g.to)}"/>`
      if(g.kind==='level')under+=line(l,y(g.y),l+w,y(g.y),'ref')
    }
  }
  const segments=[],ends=[]
  if(!poles)for(const r of rows.filter(r=>r.key!==active.key).concat(active)){
    const curve=r.v[kind],i=r.color
    const points=curve.x.map((u,j)=>[x(u),y(curve.y[j])])
    for(let j=1;j<points.length;j++)segments.push([...points[j-1],...points[j]])
    if(family&&(r.family||r.key==='now'&&r.v===variants[family.indices.at(-1)])){
      // У годографов с разным τ начало совпадает. Якорь на первой различимой ветви.
      const start=curve.marks.find(mark=>mark.kind==='frequency')
      const a=step?points.findLast(p=>p[0]<=l+w&&p[1]>=t&&p[1]<=t+h):
        start?[x(start.x),y(start.y)]:points[0]
      if(a)ends.push({r,a})
    }
    const pts=points.join(' ')
    const marker=curve.marks.find(k=>k.kind===(step?'peak':'frequency'))||curve.marks[0]
    const signs=curve.marks.filter(k=>k.kind==='frequency'||k===marker)
    traces+=`<g data-act="select:${r.key}" class="series ${r===active?'chosen':''} ${r.key==='now'&&['stale','error'].includes(S.status)?'old':''}">
      <title>${description(r.v)}</title><polyline class="hit" points="${pts}"/>
      <polyline class="trace c${i}" points="${pts}"/>
      ${r.family?'':signs.map(k=>symbol(i,x(k.x),y(k.y))).join('')}</g>`
  }
  // Подписи группы размещены за полем. Линии привязки не закрывают подписи.
  let edgeLabels=''
  if(ends.length&&!S.drag){
    ends.sort((a,b)=>a.a[1]-b.a[1])
    const gap=Math.min(23,(h-12)/Math.max(1,ends.length-1))
    let previous=t+6-gap
    ends.forEach(({r,a:[px,py]},j)=>{
      const right=l+w
      const row=Math.min(t+h-6-(ends.length-1-j)*gap,Math.max(previous+gap,py))
      previous=row
      const color='c'+r.color
      const activeClass=r.key===active.key?' chosen':''
      edgeLabels+=`<g class="familyEnd ${color}${activeClass}" data-act="select:${r.key}">
        <path d="M${px} ${py}L${right} ${py}L${right+11} ${row}"/>
        <circle cx="${px}" cy="${py}" r="2.5"/>
        ${text(right+15,row,'A '+num(r.v.A),'start')}</g>`
    })
  }
  // Выноски для демонстрации. Позиции проверяются по отрезкам и занятым местам.
  const occupied=[]
  function tag(a,b,label){
    if(S.drag)return
    const length=label.length*8+9
    for(const [dx,dy] of [[-36,-34],[-36,34],[32,-38],[32,38],[-46,-60],[46,-60],[-46,60],[46,60],[-72,-8],[72,8]]){
      const L=a+dx-(dx<0?length:0),R=L+length,T=b+dy-10,B=T+20
      if(L<l||R>l+w||T<t||B>t+h)continue
      if([...segments,...occupied].some(([u,v,p,q])=>Math.min(u,p)<R&&Math.max(u,p)>L&&Math.min(v,q)<B&&Math.max(v,q)>T))continue
      occupied.push([L,T,R,B])
      front+=line(a,b,a+dx,b+dy,'leader')+text(L+4,b+dy,label,'start','note')
      return
    }
  }
  if(S.marks&&!poles){
    for(const k of d.marks){
      if(k.kind==='frequency')continue
      const a=x(k.x),b=y(k.y)
      front+=dot(a,b,3.8,'mark')
      const label={gainCrossover:'γ = '+val(m.phaseMargin),phaseCrossover:'ω₁₈₀',
        peak:'yₘₐₓ = '+val(m.maximum),settling:T('tₚ','tₛ')+' = '+val(m.settlingTime)}[k.kind]
      if(label)tag(a,b,label)
    }
  }
  const id='crop'+kind
  box.innerHTML=`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">
  <defs><clipPath id="${id}"><rect x="${l}" y="${t}" width="${w}" height="${h}"/></clipPath></defs>
  <rect width="100%" height="100%" class="paper"/><rect x="${l}" y="${t}" width="${w}" height="${h}" class="frame"/>
  ${grid}<g clip-path="url(#${id})">${under}${traces}${front}</g>${edgeLabels}</svg>`
}

function saveFigure(){
  const svg=$('.canvas svg')
  if(!svg||S.status!=='ready'||svg.parentElement.dataset.kind==='poleZero'||S.side)return notice(T('Нужна готовая диаграмма','A ready chart is required'),true)
  const copy=svg.cloneNode(true),lines=rows()
  const height=svg.clientHeight,width=Math.max(700,svg.clientWidth)
  function style(source,target){
    const computed=getComputedStyle(source)
    for(const k of ['fill','stroke','stroke-width','stroke-dasharray','font','paint-order','opacity','color'])
      target.style[k]=computed[k]
    Array.from(source.children).forEach((el,i)=>style(el,target.children[i]))
  }
  style(svg,copy)
  copy.querySelector('.paper').setAttribute('width',svg.clientWidth)
  copy.querySelector('.paper').setAttribute('height',height)
  const total=height+lines.length*48+16
  copy.setAttribute('width',width)
  copy.setAttribute('height',total)
  copy.setAttribute('viewBox',`0 0 ${width} ${total}`)
  copy.insertAdjacentHTML('afterbegin',`<rect width="100%" height="100%" fill="${getComputedStyle($('.paper')).fill}"/>`)
  const ink=getComputedStyle(svg).fill
  lines.forEach((r,i)=>{
    const y=height+i*48+10
    const chosen=r.key===S.selected
    const line=seriesName(r)+(chosen?T(' · выбрана',' · selected'):'')+' · '+stability(r.v)
    const details=description(r.v).split(' · ').filter((_,j)=>j!==2).join(' · ')
    const holder=document.createElement('span')
    holder.innerHTML=keyLine(r.color)
    holder.style.position='fixed'
    document.body.append(holder)
    const key=holder.firstChild,clone=key.cloneNode(true)
    style(key,clone)
    holder.remove()
    clone.setAttribute('x',14);clone.setAttribute('y',y);clone.setAttribute('width',32);clone.setAttribute('height',14)
    copy.append(clone)
    for(const [j,label] of [line,details].entries()){
      copy.insertAdjacentHTML('beforeend',`<text class="legend" x="55" y="${y+12+j*19}" fill="${ink}" font-family="sans-serif" font-weight="${chosen&&!j?700:400}" font-size="14">${esc(label)}</text>`)
    }
  })
  download('TAU-4.svg','image/svg+xml',new XMLSerializer().serializeToString(copy))
}
