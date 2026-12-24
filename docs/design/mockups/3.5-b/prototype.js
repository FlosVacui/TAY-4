'use strict'
const $=q=>document.querySelector(q),all=q=>Array.from(document.querySelectorAll(q))
const params=new URLSearchParams(location.search)
const app=$('#app'),modal=$('dialog')
const tabs={
 system:['tf'],roots:['rootTable','rootLocus'],routh:['routhGrid','hurwitz'],
 freq:['nyquist','bode','magnitude','freqTable'],process:['process'],minimum:['minimumTable','minimum'],
 analysis:['poleZero','rootLocusK','nichols','describingFunction','harmonic','phasePortrait','dPartition2','dPartition1','closedBode','sensitivity','weight','stepByRoots']
}
const tabIds=Object.keys(tabs)
const signs={ready:'✓',error:'!',stale:'↻',computing:'◷',partial:'Ⅱ',empty:'○'}
const variants=DATA.variants
const S={lang:params.get('lang')==='en'?1:0,theme:params.get('theme')||'light',mac:false,
 left:true,right:true,panel:'',grid:true,marks:true,circle:true,thick:false,auto:true,compat:false,locked:false,
 view:{},tab:'freq',side:'',progress:0,history:[],redo:[],fullTime:false}
const T=(ru,en)=>S.lang?en:ru,tr=k=>DATA.dict[S.lang][k]||k
const esc=s=>String(s).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;')
const num=a=>String(a).replace('-', '−').replace('.',T(',','.'))
const rich=a=>esc(a).replaceAll('*','').replace(/_\{(.+?)\}/g,'<sub>$1</sub>')
const btn=(a,html,title='',extra='')=>`<button type="button" data-act="${a}" ${title?'title="'+esc(title)+'" aria-label="'+esc(title)+'"':''} ${extra}>${html}</button>`
const tool=(a,img,title=cmd(a),extra='')=>btn(a,icon(img),title,extra)
const val=m=>m?.[S.lang]??({unstable:T('Система неустойчива','Unstable system'),notSettled:T('За время расчёта процесс не установился','Did not settle within the simulation time')}[m?.reason]||T('Нет в образце','No sample'))
const statusText=s=>s==='partial'?T('Прервано','Stopped'):tr('state.'+s)
const title=id=>id===4?T('Контур с запаздыванием','Loop with delay'):T('Усиление объекта','Plant gain')
const view=tab=>S.view[tab]||(tab==='routh'&&current().id===4?'hurwitz':tabs[tab][0])
const current=()=>variants[S.index]
const short=v=>(v.id===4?'τ':'K')+' '+num(v.A)+' · R'+DATA.links[v.id][1].type+' · '+(v.summary.pade?'P'+v.summary.pade:'—')
const description=v=>`${title(v.id)} · W5 · ${v.id===4?'τ = '+num(v.A)+' '+tr('unit.s'):'K = '+num(v.A)} · R${DATA.links[v.id][1].type} ${tr(DATA.links[v.id][1].name)} · T₁ = ${num('0.73')} · T₂ = ${num('0.37')} · h · ${T('Паде','Padé')} ${v.summary.pade||'—'}`
const kindOf=tab=>tab==='process'?'process':tab==='freq'?'nyquist':'poleZero'
const rows=()=>[{key:'now',v:current(),color:0},...S.pins.map(i=>({key:String(i),v:variants[i],color:S.colors[i]}))]
const selected=()=>rows().find(r=>r.key===S.selected)||rows()[0]
const seriesTab=()=>['freq','process'].includes(S.tab)
const active=()=>seriesTab()?selected():rows()[0]
const seriesTitle=r=>(r.key==='now'?T('Текущий','Current'):T('Закреплено','Pinned'))+' · '+description(r.v)
const tight=()=>innerWidth<960||innerHeight<495
const focus=q=>$(q)?.focus({preventScroll:true})
function loadScene(key){
  clearInterval(S.timer)
  const gain=key==='gain'||key==='compare'
  const index=gain?7:1
  const pins=key==='nine'?[0,2,3,4,5,6,7,8]:key==='compare'?[5,6,8,9,10,11]:key==='delay'||gain||key==='fix'?[]:[0,2,3,4]
  Object.assign(S,{index,pins,colors:Object.fromEntries(pins.map((p,j)=>[p,j+1])),selected:'now',
    tab:gain?'process':'freq',view:{},status:'ready',side:'',panel:'',bad:'',unsupported:false,
    letters:{A:variants[index].A,B:'0',C:'0',D:'0'},dirty:false,history:[],redo:[],swap:false,locked:false,nonlinear:false,open:'h',compat:false})
  if(key==='fix'){S.letters.A='1x';S.bad='A';S.status='error'}
  render()
}
function heading(tab){
 const k=view(tab),list=tabs[tab]
 const name=k==='nyquist'?T('Годограф Найквиста','Nyquist plot'):tr('view.'+k)
 return `<div class="heading">${list.length>1?btn('views',name+icon('down'),'','class="title"'):'<h1>'+name+'</h1>'}
 <div class="tools">${tool('side','layers',T('Рядом с…','Side by side…'))}${tool('grid','grid')}${tool('options','tune',T('Настройки и состояния','Settings and states'))}</div></div>`
}
function stateButton(){
 return btn('states',signs[S.status]+' '+statusText(S.status),'',`class="state ${S.status}"`)
}
function settings(tab){
 const sec=tr('unit.s')
 const setting=tab==='freq'?btn('openLoop',T('Размыкание','Open at')+' <b>'+S.open+'</b>'+icon('down'))+
 (view(tab)==='nyquist'?`<label class="circle"><input type="checkbox" data-act="circle" ${S.circle?'checked':''}>${T('Окружность','Unit circle')}</label>`:''):
 tab==='process'?btn('fullTime',T('Показано','Visible')+' 0–'+(current().id===4?'10':S.fullTime?'40':'12')+' '+sec+icon('down'))+'<span>'+T('Расчёт до ','Simulate to ')+(current().id===5?'40':'10')+' '+sec+'</span>':
 tab==='analysis'?btn('views',tr('tab.analysis')+' · '+(tabs.analysis.indexOf(view(tab))+1)+' / 12') :
 btn('prop:W',tr('link.5')+icon('next'))
 return `<div class="settings">${setting}${stateButton()}</div>`
}
function tableMarkup(t){
 return `<table><thead><tr>${t.heads.map(c=>'<th>'+rich(c[S.lang])+'</th>').join('')}</tr></thead>
 <tbody>${t.rows.map(row=>'<tr>'+row.map(c=>'<td>'+rich(c[S.lang])+'</td>').join('')+'</tr>').join('')}</tbody></table>`
}
function allMetrics(group){
 return `<dl>${Object.entries(group).map(([k,v])=>`<dt>${rich(tr('ind.'+k))}<small>${rich(tr('ind.'+k+'.info'))}</small></dt><dd data-metric="${k}">${val(v)}</dd>`).join('')}</dl>`
}
function content(tab,other=false){
 const k=view(tab),v=current()
 const head=other?`<div class="heading"><b>${tr('tab.'+tab)}</b>${tool('removeSide','close',tr('cmd.close'))}</div>`:''
 const panel=body=>head+'<section class="sheet" tabindex="0">'+body+'</section>'
 if(S.status==='empty'||S.status==='error')return panel(`<h2>${statusText(S.status)}</h2>${S.status==='error'?btn(S.bad?'focus:'+S.bad:'options',S.bad?error(S.bad):T('Посмотреть причину','Review issue')):btn('recalc',cmd('recalc'))}`)
 if(k==='tf')return panel(structure()+DATA.links[v.id].map(link=>btn('prop:'+link.position,link.position+' · '+tr(link.name)+' '+math(link.formula))).join(''))
 if(k==='rootLocusK')return panel(`<h2>${T('Отдельный образец · UC-03b','Separate sample · UC-03b')} · A = ${DATA.critical.A}</h2>${allMetrics(DATA.critical.metrics)}`)
 const result=v[k==='minimumTable'?'minimum':k]
 if(['routhGrid','rootTable','freqTable','minimumTable','hurwitz'].includes(k)&&result){
   return panel(result.tables.map((t,i)=>`<h2>${result.tables.length>1?(t.kind==='zeros'?T('Нули','Zeros'):T('Корни','Roots')):tr('view.'+k)}${['minimumTable','routhGrid'].includes(k)?'':' · A = '+num(v.A)}</h2>${tableMarkup(t)}`).join(''))
 }
 if(['nyquist','process','poleZero'].includes(k)&&result)
   return head+`<div class="canvas" tabindex="0" data-kind="${k}" aria-label="${tr('view.'+k)}"></div>`
 return panel(`<h2>${tr('view.'+k)}</h2><p>${T('В прототипе нет этого представления для текущего набора.','This view is unavailable for this set in the prototype.')}</p>${['minimumTable','routhGrid'].includes(k)?btn('scene:gain',title(5)):btn('views',T('Выбрать вид','Choose view'))}`)
}
function strip(){
 if(!seriesTab()||['empty','error'].includes(S.status))return ''
 const r=active(),k=kindOf(S.tab),m=r.v[k].metrics
 const parts=k==='nyquist'?[['ωс','gainCrossover'],['ω₁₈₀','phaseCrossover'],['γ','phaseMargin']]:
 k==='process'?[['y∞','steadyState'],[T('tₚ','tₛ'),'settlingTime']]:[['η','stabilityDegree'],['μ','oscillationIndex']]
 return `<div class="strip">${btn('metrics',keyLine(r.color)+short(r.v),seriesTitle(r))}${parts.map(([label,id])=>`<span>${label} <b>${val(m[id])}</b></span>`).join('')}</div>`
}
function main(){
 let banner=''
 if(S.status==='computing')banner=`<progress value="${S.progress}" max="100"></progress><span id="percent">${S.progress}%</span>${btn('stop',cmd('stop'))}`
 if(S.status==='partial')banner=btn('resume',T('Продолжить','Resume'))
 if(S.status==='stale')banner=S.unsupported?T('Нет образца для этих данных. Показан прошлый результат.','No sample for these settings. Previous result shown.'):T('Устарел только текущий результат','Only the current result is stale')
 return `<main>${heading(S.tab)}${settings(S.tab)}${banner?'<div class="banner">'+banner+(S.unsupported?btn('presets',T('Значения A','A values')):'')+'</div>':''}
 <div class="work ${S.side?'split':''}"><article>${content(S.tab)}</article>${S.side?'<article>'+content(S.side,true)+'</article>':''}</div>
 ${strip()}</main>`
}
function error(l){
 return T('В поле '+l+' введите число. Дробную часть отделите запятой или точкой.','Enter a number in '+l+'. Use a decimal point or comma.')
}
function fields(){
 const items=variants.filter(v=>v.id===current().id)
 return `<section class="values"><div class="caption">${btn('prop:W',T('Объект управления W','Plant W')+icon('next'))}
 ${btn('presets',T('Значения A','A values')+icon('down'))}</div>
 <div class="letters">${Object.keys(S.letters).map(l=>`<label>${l}<input id="${l}" value="${esc(num(S.letters[l]))}" title="${esc(num(S.letters[l]))}" autocomplete="off" aria-invalid="${S.bad===l}" ${S.locked?'readonly':''}></label>`).join('')}</div>
 ${S.bad?`<div role="alert">${error(S.bad)}</div>`:''}
 <label class="slider">A = ${current().id===4?'τ':'K'}<input id="slider" type="range" min="0" max="${items.length-1}" value="${items.indexOf(current())}" aria-valuetext="${num(current().A)}" ${S.locked?'disabled':''}></label></section>`
}
function summary(){
 if(!seriesTab()||['empty','error'].includes(S.status)&&active().key==='now')return ''
 const r=active(),m=r.v[kindOf(S.tab)].metrics
 const pairs=S.tab==='freq'?[[T('Запас по фазе','Phase margin'),'phaseMargin'],[T('Запас по модулю','Gain margin'),'gainMargin']]:
 S.tab==='process'?[[T('Перерегулирование','Overshoot'),'overshoot'],[T('Статическая ошибка','Steady-state error'),'steadyError']]:
 [['η','stabilityDegree'],['μ','oscillationIndex']]
 return btn('metrics',pairs.map(([label,id])=>`<span>${label}<strong class="${!m[id]||m[id].reason?'reason':''}" data-metric="${id}">${val(m[id])}</strong></span>`).join('')+icon('next'),T('Все показатели','All metrics'),'class="metrics"')
}
function studyDetails(){
 const result=current()[view(S.tab)==='minimumTable'?'minimum':view(S.tab)]
 return `<section class="studyDetails"><b>${tr('tab.'+S.tab)} · ${tr('view.'+view(S.tab))}</b>
 ${result&&Object.keys(result.metrics).length?allMetrics(result.metrics):btn('metrics',T('Все показатели','All metrics')+icon('next'))}
 ${btn('side',cmd('side')+icon('layers'))}</section>`
}
function comparison(){
 const freq=S.tab==='freq'
 const keys=freq?['phaseMargin','gainMargin']:['overshoot','steadyError']
 return `<section class="compare"><div class="caption"><b>${T('Сравнение','Comparison')} · ${rows().length}/9</b>
 ${tool('hold','pin',cmd('hold'),'class="pin" '+(S.pins.length>=8?'disabled':''))}</div>
 <div class="scroll"><div class="row labels"><span>${T('Вариант','Variant')}</span><span>${freq?'γ':'σ'}</span><span>${freq?'Gₘ':'ε'}</span></div>
 ${rows().map(r=>{
   const now=r.key==='now',picked=active().key===r.key
   const m=r.v[kindOf(S.tab)].metrics
   return `<div class="row ${now?'now':''} ${picked?'selected':''}">
   ${btn('select:'+r.key,`<span>${keyLine(r.color)}${short(r.v)}<small>${now?T('Текущий','Current')+' · '+statusText(S.status):T('Снимок','Snapshot')}</small></span>`+
    keys.map(id=>`<span data-metric="${id}" class="${!m[id]||m[id].reason?'reason':''}">${now&&['empty','error'].includes(S.status)?statusText(S.status):val(m[id])}</span>`).join(''),seriesTitle(r),`class="sample" aria-pressed="${picked}" tabindex="${picked?0:-1}"`)}
   ${now?tool('metrics','more',T('Все показатели','All metrics')):tool('drop:'+r.key,'close',T('Снять','Unpin')+' '+short(r.v))}</div>`
 }).join('')}</div></section>`
}
function structure(){
 return `<section class="structure"><div class="caption">${btn('options',T('Схема системы','System diagram')+icon('next'))}${tool('right','panel',T('Свернуть','Collapse'))}</div>
 <div class="diagram" tabindex="0" aria-label="${tr('menu.scheme')}">${scheme(S.swap)}</div></section>`
}
function rail(){
 return `<nav>${tabIds.map((id,i)=>{
   const s=id===S.tab?S.status:(id==='minimum'&&current().id===4?'empty':'ready')
   return btn('tab:'+id,icon(id)+`<span>${tr('tab.'+id)}</span><i class="${s}">${signs[s]}</i>`,tr('tab.'+id)+' · '+statusText(s)+' · '+mod()+(i+1),`aria-pressed="${S.tab===id}" tabindex="${S.tab===id?0:-1}"`)
 }).join('')}</nav>`
}
function header(){
 const action=S.status==='computing'?'stop':S.status==='partial'?'resume':'recalc'
 const label=action==='resume'?T('Продолжить','Resume'):cmd(action)
 return `<header>${tool('menu','menu',T('Меню','Menu'))}${btn('scenes',icon('logo')+'<b>ТАУ-4</b>',T('Примеры','Examples'),'class="brand"')}
 ${btn('scenes',icon('file')+`<span>${title(current().id)}.json${S.dirty?' •':''}</span>`+icon('down'),'','class="filename"')}
 <div class="tools">${tool('save','save')}${tool('undo','back',cmd('undo'),'class="optional"')}
 ${btn('hold',icon('pin')+'<span>'+T('Закрепить','Pin')+'</span>',cmd('hold'),S.pins.length>=8?'disabled':'')}
 ${btn('export',icon('export')+'<span>'+T('Экспорт','Export')+'</span>',cmd('export'))}
 ${tool('screen','screen',cmd('screen'),'class="optional"')}
 ${btn(action,icon(action==='stop'?'close':'run')+label+(action==='recalc'?'<kbd>F9</kbd>':''),'','class="primary"')}</div></header>`
}
function plot(){
 all('.canvas').forEach(el=>{
   const k=el.dataset.kind,p=k==='poleZero'
   draw(el,k,p?[rows()[0]]:rows(),p?rows()[0]:selected())
 })
}
function render(target){
 const scroll=$('.scroll')?.scrollTop||0
 document.documentElement.lang=T('ru','en')
 document.documentElement.dataset.theme=S.theme
 if(!tight()&&!S.screen)S.panel=''
 const collapsed=!S.right||tight()||S.screen
 app.className=[!S.left||S.screen?'slim':'',collapsed?'compact':'',S.panel?'overlay':'',S.thick?'heavy':''].join(' ')
 const s=current().summary
 app.innerHTML=`${S.mac?macbar():''}${header()}<div class="workspace">${rail()}${main()}
 <aside>${structure()}${fields()}${summary()}${seriesTab()?comparison():studyDetails()}</aside></div>
 <footer>${tool('left','panel',T('Исследования','Studies'))}
 <span class="system">${S.status==='ready'?(s.state==='stable'?T('Устойчива','Stable'):T('Неустойчива','Unstable')):statusText(S.status)} · ${T('Порядок','Order')} ${s.order} ${s.pade?'('+T('Паде','Padé')+' '+s.pade+')':''}</span>
 ${btn('options',(S.locked?'▣ ':'')+(S.compat?'1.1':T('Основной режим','Standard mode')),'','class="mode"')}
 <span class="spacer"></span>${btn('options',T('Прототип Б','Prototype B'),'','class="proto"')}${btn('language',T('RU','EN'))}
 ${btn('themes',tr('cmd.theme'+({light:'Light',dark:'Dark',hc:'Hc'})[S.theme]),'','class="theme"')}
 ${btn('right',(seriesTab()?T('Сравнение','Comparison'):T('Параметры','Parameters'))+icon('panel'))}</footer>`
 if($('.scroll'))$('.scroll').scrollTop=scroll
 plot()
 if(target)focus(target)
}
function select(key,where){
 if(!seriesTab())return
 S.selected=key
 render(where==='chart'?'.canvas':`.sample[data-act="select:${key}"]`)
 const el=$('.sample[aria-pressed=true]'),scroll=$('.scroll')
 if(el&&key!=='now'){
   const a=el.getBoundingClientRect(),b=scroll.getBoundingClientRect()
   if(a.bottom>b.bottom)scroll.scrollTop+=a.bottom-b.bottom
   const pinned=$('.now').getBoundingClientRect().bottom
   if(a.top<pinned)scroll.scrollTop-=pinned-a.top
 }
}
function accept(l,text,keepFocus=true){
 if(S.locked)return
 clearInterval(S.timer)
 const raw=text.trim().replace('−','-').replace(',','.')
 const valid=/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(raw)
 const cleaned=raw.replace(/(\.\d*?)0+$/,'$1').replace(/\.$/,'').replace(/^\+/,'')
 S.dirty=true
 S.history.push({...S.letters})
 S.redo=[]
 S.letters[l]=valid?cleaned:text
 S.bad=Object.keys(S.letters).find(k=>!/^[-+]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(S.letters[k]))||''
 const i=variants.findIndex(v=>v.A===S.letters.A&&v.id===current().id)
 S.unsupported=i===-1||S.swap||S.nonlinear||S.open!=='h'||S.compat||['B','C','D'].some(k=>S.letters[k]!=='0')
 if(!S.bad&&!S.unsupported&&S.auto)S.index=i
 S.status=S.bad?'error':S.unsupported||!S.auto?'stale':'ready'
 S.selected='now'
 render(keepFocus?'#'+l:'')
 if(keepFocus)$('#'+l).select()
}
function run(resume=false){
 if(S.bad){act('focus:'+S.bad);return}
 if(S.unsupported)return notice(T('Для этой комбинации нет образца','No sample for this combination'),true)
 clearInterval(S.timer)
 S.status='computing'
 if(!resume)S.progress=0
 render()
 S.timer=setInterval(()=>{
   if(modal.open)return
   S.progress+=5
   if(S.progress>=100){
     clearInterval(S.timer)
     S.index=variants.findIndex(v=>v.id===current().id&&v.A===S.letters.A)
     S.status='ready';render()
   }else if($('#percent')){
     $('progress').value=S.progress;$('#percent').textContent=S.progress+'%'
   }
 },350)
}
function notice(message,warning=false){
 const el=document.createElement('div')
 el.innerHTML=`<span>${warning?'!':'✓'} ${esc(message)}</span>${tool('dismiss','close',tr('cmd.close'))}`
 let origin=document.activeElement
 el.querySelector('button').onclick=()=>{el.remove();if(origin?.isConnected)origin.focus();else focus('header button')}
 $('#notifications').append(el)
 if(!warning){
   let ticks=80
   const timer=setInterval(()=>{
     if(!el.isConnected||(!modal.open&&!el.matches(':focus-within')&&!--ticks)){el.remove();clearInterval(timer)}
   },100)
 }
}
function download(name,mime,text){
 const a=document.createElement('a')
 a.href=URL.createObjectURL(new Blob([text],{type:mime}));a.download=name;a.click()
 setTimeout(()=>URL.revokeObjectURL(a.href),5000)
 notice(T('Передано браузеру','Sent to browser')+' · '+name)
}
function math(f){
 const part=math
 switch(f.t){
 case 'frac':return `<span class="frac"><span>${part(f.num)}</span><span>${part(f.den)}</span></span>`
 case 'sum':return f.items.map((v,i)=>(v.minus?'−':i?' + ':'')+part(v.node)).join('')
 case 'mul':return f.items.map(v=>v.t==='sum'?'('+part(v)+')':part(v)).join(' ')
 case 'sub':return part(f.base)+'<sub>'+part(f.index)+'</sub>'
 case 'pow':return part(f.base)+'<sup>'+part(f.exp)+'</sup>'
 default:return esc(f.text||'—')
 }
}
function props(pos){
 const link=DATA.links[pos==='N'&&S.nonlinear?8:current().id].find(e=>e.position===pos)
 dialog(pos+' · '+tr(link.name),`<div class="formula">${pos}(p) = ${math(link.formula)}</div>
 ${link.params.map((p,i)=>`<label class="param"><b>${rich(p.name)}</b> <span>${rich(tr(p.hint))}</span><input readonly value="${num(link.values[i]||'—')}"></label>`).join('')}
 <p>${T('Параметры образца доступны для просмотра. Значение A меняется в рабочем окне.','Sample parameters are read-only. Edit A in the workspace.')}</p>
 ${btn('focus:A',T('К значению A','Go to A'))}${btn('options',tr('menu.scheme'))}`)
}
let pointerDown=false
document.addEventListener('pointerdown',()=>{pointerDown=true})
for(const type of ['pointerup','pointercancel'])document.addEventListener(type,()=>{pointerDown=false;setTimeout(flushField,0)})
let leavingField
function flushField(){
 const el=leavingField
 leavingField=null
 if(!el?.isConnected||el.value===num(S.letters[el.id]))return
 const next=document.activeElement
 accept(el.id,el.value,false)
 if(next.id)focus('#'+next.id)
 else if(next.dataset.act)focus(`button[data-act="${next.dataset.act}"]`)
}
document.addEventListener('click',e=>{
 const action=e.target.closest('[data-act]')?.dataset.act
 if(action)flushField()
 if(action==='dismiss')return
 if(action?.startsWith('select:')&&e.target.closest('.series')){
   if(!seriesTab()&&S.side)act('tab:'+S.side)
   select(action.slice(7),'chart')
 }
 else if(action)act(action)
 else if(e.target===modal&&e.clientX<modal.getBoundingClientRect().left)closeModal()
})
document.addEventListener('focusin',e=>{
 if(e.target.matches('.letters input'))e.target.select()
})
document.addEventListener('change',e=>{
 if(e.target.matches('.letters input')){
   const el=e.target
   // Дать указателю завершить щелчок. Команда всегда читает уже принятый ввод.
   leavingField=el
   if(!pointerDown)setTimeout(flushField,0)
 }
})
document.addEventListener('input',e=>{
 if(e.target.id!=='slider')return
 const slider=e.target
 const variant=variants.filter(v=>v.id===current().id)[slider.value]
 if(!S.drag)S.beforeDrag=S.index
 if(S.auto&&!S.swap&&!S.nonlinear&&S.open==='h'&&!S.compat)S.index=variants.indexOf(variant)
 S.selected='now';S.drag=true
 $('#A').value=num(variant.A)
 slider.setAttribute('aria-valuetext',num(variant.A))
 plot()
})
document.addEventListener('change',e=>{
 if(e.target.id==='slider'){
   S.drag=false;S.index=S.beforeDrag??S.index;accept('A',$('#A').value,false);focus('#slider')
 }
})
document.addEventListener('keydown',e=>{
 const el=e.target,key=e.key,ctrl=e.ctrlKey||e.metaKey
 if(el.closest('#notifications')&&key==='Escape'){el.click();return}
 const dispatch=id=>{
   e.preventDefault()
   if(el.matches('.letters input')&&el.value!==num(S.letters[el.id]))accept(el.id,el.value,false)
   act(id)
 }
 if(modal.open){
   if(key==='Escape')return dispatch('close')
   if(['ArrowDown','ArrowUp'].includes(key)){
     const items=all('dialog button')
     e.preventDefault();items[(items.indexOf(el)+(key==='ArrowDown'?1:-1)+items.length)%items.length].focus()
   }
   return
 }
 if(el.matches('.letters input')){
   if(key==='Enter'){e.preventDefault();return accept(el.id,el.value)}
   if(key==='Escape'&&S.bad===el.id){accept(el.id,el.id==='A'?current().A:'0');return}
   if(key==='Escape'){el.value=num(S.letters[el.id]);el.select();return}
   if(ctrl&&['a','c','x','z','y','v'].includes(key.toLowerCase()))return
 }
 if(ctrl&&['PageUp','PageDown'].includes(key))return dispatch(key==='PageUp'?'prevView':'nextView')
 if(ctrl&&key==='Tab')return dispatch(e.shiftKey?'prevTab':'nextTab')
 if(ctrl&&/^Digit[1-7]$/.test(e.code))return dispatch('tab:'+tabIds[Number(e.code.slice(-1))-1])
 if(el.closest('nav')&&key.startsWith('Arrow')){
   const items=all('nav button')
   e.preventDefault();items[(items.indexOf(el)+(['ArrowUp','ArrowLeft'].includes(key)?6:1))%7].focus();return
 }
 if(seriesTab()&&el.matches('.sample,.canvas')&&['ArrowUp','ArrowDown'].includes(key)){
   e.preventDefault()
   const r=rows(),i=r.findIndex(row=>row.key===S.selected)
   return select(r[(i+(key==='ArrowUp'?-1:1)+r.length)%r.length].key,el.matches('.canvas')?'chart':'row')
 }
 if(el.matches('.diagram')&&!ctrl&&/^Key[WRHGNFVZQ]$/.test(e.code)){
   const k=e.code.slice(-1)
   return dispatch('prop:'+({Q:'g',F:'f',V:'v',Z:'z'}[k]||k))
 }
 if(e.altKey&&['1','2','3'].includes(key)||ctrl&&key==='F6'){
   e.preventDefault()
   const areas=['.diagram','.values button','#A']
   const i=ctrl?(areas.findIndex(q=>el.matches(q))+1)%3:Number(key)-1
   S.right=true;S.panel=tight()||S.screen?'open':''
   render(areas[i]);return
 }
 if(key==='Escape'&&e.shiftKey)return dispatch('stop')
 if(key==='Escape'){
   if(S.panel)return dispatch('right')
   if(S.screen)return dispatch('screen')
   if(S.status==='computing')return dispatch('stop')
   return
 }
 const sequence=(ctrl?'Ctrl+':'')+(e.shiftKey?'Shift+':'')+(e.code.startsWith('Key')?e.code.slice(3):key)
 if(S.mac&&sequence==='Ctrl+Q')return dispatch('quit')
 for(const [a,ks] of Object.entries(keys)){
   if(!a.startsWith('prop:')&&ks.split(' / ').includes(sequence))return dispatch(a)
 }
})
window.addEventListener('resize',()=>{
 const field=document.activeElement.matches('.letters input')?document.activeElement:null
 render(field?'#'+field.id:'')
 if(field){
   const el=$('#'+field.id)
   el.value=field.value
   el.setSelectionRange(field.selectionStart,field.selectionEnd)
 }
})
loadScene(params.get('scene')||'default')
if(params.has('start'))examples()
