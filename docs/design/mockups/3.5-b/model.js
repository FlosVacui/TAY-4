// Снимок хранит точный вариант из набора. Результат выбирается для открытого вида.
function manualRows(){
 return S.pins.map(i=>({key:String(i),v:variants[i],color:S.colors[i]}))
}
function familyRows(){
 if(!S.family)return []
 return variants.map((v,i)=>({key:'f'+i,v,color:1+i%8,family:true})).filter(r=>r.v.id===S.family).slice(0,12)
}
function pinReason(){
 if(S.pins.length>=8)return T('Уже закреплено 8 снимков. Снимите один, чтобы добавить новый.','Eight snapshots pinned. Unpin one to add another.')
 if(S.status!=='ready')return T('Дождитесь готового результата','Wait for a ready result')
 if(S.pins.includes(S.index))return T('Этот вариант уже закреплён','Already pinned')
 return ''
}
function variantState(){
 const {index,letters,swap,nonlinear,compat,loops,dirty,selected,unsupported,states}=S
 return {index,letters:{...letters},swap,nonlinear,compat,loops:{...loops},dirty,selected,unsupported,
   states:Object.fromEntries(Object.entries(states).map(([k,s])=>[k,s==='computing'?'partial':s]))}
}
function recordChange(){
 S.history.push(variantState())
 S.redo=[]
 S.dirty=true
}
function undoChange(back){
 const from=back?S.history:S.redo,to=back?S.redo:S.history
 if(!from.length||S.locked)return
 to.push(variantState())
 cancelJobs()
 Object.assign(S,from.pop())
 if(!rows().some(r=>r.key===S.selected))S.selected='now'
}
function restoreVariant(key){
 if(S.locked)return notice(cmd('lock'),true)
 const r=rows().find(row=>row.key===key)
 if(!r)return
 recordChange()
 cancelJobs()
 Object.assign(S,{index:variants.indexOf(r.v),letters:{A:r.v.A,B:'0',C:'0',D:'0'},swap:false,nonlinear:false,
   compat:false,loops:{},states:{},selected:'now',unsupported:false})
 render('#A')
 $('#A').select()
 notice(T('Текущий вариант восстановлен. Отмена — ','Current variant restored. Undo with ')+keyText('undo'))
}
function normalize(text){
 const raw=text.trim().replace('−','-').replace(',','.')
 if(!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(raw))return null
 return raw.replace(/[eE][+-]?0+$/,'').replace(/(\.\d*?)0+$/,'$1').replace(/\.$/,'').replace(/^\+/,'').replace(/^(-?)\./,'$10.')
}
function badLetters(){
 return Object.keys(S.letters).filter(l=>normalize(S.letters[l])===null)
}
function accept(letter,text,keepFocus=true){
 if(S.locked)return
 const value=normalize(text)??text
 if(S.letters[letter]!==value){
   recordChange()
   S.letters[letter]=value
   refreshModel()
 }else if(!keepFocus)return
 render(keepFocus?'#'+letter:'')
 if(!keepFocus)return
 const input=$('#'+letter)
 if(S.bad){
   const i=input.value.search(/[^0-9+−.,eE-]/)
   if(i>=0){input.setSelectionRange(i,i+1);return}
 }
 input.select()
}
function refreshModel(){
 cancelJobs()
 S.states={}
 const i=variants.findIndex(v=>v.A===S.letters.A&&v.id===current().id)
 S.unsupported=i===-1||S.swap||S.nonlinear||S.compat||['B','C','D'].some(k=>S.letters[k]!=='0')
 if(!S.bad&&!S.unsupported&&S.auto)S.index=i
 if(!S.bad&&!S.auto)for(const id of Object.values(tabs).flat())S.states[id]='stale'
 S.selected='now'
}
function statusFor(tab){
 const k=view(tab)
 if(S.bad)return 'error'
 if(tab==='minimum'&&!selected().v.minimum)return 'empty'
 if(S.unsupported||S.loops[k]==='x')return 'stale'
 return S.states[k]||'ready'
}
function cancelJobs(){
 for(const job of Object.values(S.jobs||{}))clearInterval(job.timer)
 S.jobs={}
}
function stopJob(k){
 if(!S.jobs[k])return
 clearInterval(S.jobs[k].timer)
 S.states[k]='partial'
}
function run(resume=false){
 const k=view(S.tab)
 if(resume&&k!=='process')return
 if(S.bad)return act('focus:'+S.bad)
 if(S.unsupported||S.loops[k]==='x'||S.tab==='minimum'&&!current().minimum)
   return notice(T('Для этой комбинации нет образца','No sample for this combination'),true)
 if(resume&&S.status==='ready')return notice(T('Продолжение за пределы записанного интервала требует ядра.','Extending the recorded interval requires the core.'),true)
 stopJob(k)
 const job={progress:resume?S.jobs[k]?.progress||0:0}
 S.jobs[k]=job
 S.status='computing'
 render('header .primary')
 job.timer=setInterval(()=>{
   if(modal.open)return
   job.progress+=5
   if(job.progress>=100){
     clearInterval(job.timer)
     const index=variants.findIndex(v=>v.id===current().id&&v.A===S.letters.A)
     if(index>=0)S.index=index
     S.states[k]='ready'
     delete S.jobs[k]
     render(anchor(),true)
   }else if(k===view(S.tab)&&$('#percent')){
     $('progress').value=job.progress;$('#percent').textContent=job.progress+'%'
   }
 },350)
}

// Логическая позиция фокуса переживает перестроение DOM.
function anchor(el=document.activeElement){
 if(!el||el===document.body)return ''
 if(el.id)return '#'+CSS.escape(el.id)
 if(el.matches('header .primary'))return 'header .primary'
 if(el.matches('.canvas,.diagram'))return el.matches('.canvas')?'.canvas':'.diagram'
 if(el.dataset.act){
   const region=el.closest('footer,header,aside,main,nav,.mac')
   const scope=region?.matches('.mac')?'.mac':region?.localName||''
   return scope+' '+el.localName+'[data-act="'+el.dataset.act+'"]'
 }
 return ''
}
function restoreFocus(target){
 if(modal.open)return
 if(!target)return
 const node=$(target)
 if(node?.getClientRects().length){
   node.focus({preventScroll:true})
   if(node.closest('.scroll'))node.scrollIntoView({block:'nearest'})
   return
 }
 if(target)focus('footer [data-act="right"]')
}
