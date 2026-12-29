// Список меню `3.2. Команды оболочки остаются видимыми с объяснением.
function mod(){return S.mac?'⌘':'Ctrl+'}
function menus(){
 return {
   file:'new open openWindow recent scenes save saveAs saveControl2 picture export csv tableOut screenshot windowshot print quit',
   edit:'undo redo copy copyText copyLatex mathcad hold unhold',
   scheme:'swap tf slider lock positions nonlinear',
   study:tabIds.map(id=>'tab:'+id).join(' ')+' view:nyquist view:bode view:magnitude view:freqTable rootTable family limits',
   analysis:tabs.analysis.map(id=>'view:'+id).join(' '),
   calc:'recalc stop stopAll restart auto calcParams compat states',
   view:'side detach restore metrics values screen grid thick marks zoomBack zoomHome cursorCrossover themes language scale mac',
   help:'context keys control cli saveLog about'
 }
}
const keys={new:'Ctrl+N',open:'Ctrl+O',save:'Ctrl+S',saveAs:'Ctrl+Shift+S',picture:'F7',export:'Shift+F7',
 screenshot:'F5',windowshot:'F6',print:'Ctrl+P',quit:'F10',undo:'Ctrl+Z',redo:'Ctrl+Y / Ctrl+Shift+Z',copy:'Ctrl+C',
 hold:'Ctrl+Shift+P',recalc:'F9 / Ctrl+R',stop:'Esc',stopAll:'Shift+Esc',zoomBack:'Backspace',zoomHome:'Home',cursorCrossover:'C',screen:'F4',context:'F1',keys:'F2',control:'F3',
 focusScheme:'Alt+1',focusProperties:'Alt+2',focusValues:'Alt+3',focusNext:'Ctrl+F6',
 nextTab:'Ctrl+Tab',prevTab:'Ctrl+Shift+Tab',nextView:'Ctrl+PageDown',prevView:'Ctrl+PageUp',scale:'Ctrl+± / Ctrl+0',
 ...Object.fromEntries(['W','R','H','G','N','f','v','z','g'].map(l=>['prop:'+l,l==='g'?'Q':l.toUpperCase()]))}
function cmd(a){
 const [prefix,id]=a.split(':')
 if(a==='hold')return T('Закрепить вариант','Pin variant')
 if(['menu','tab','view'].includes(prefix))return prefix==='menu'&&id==='analysis'?tr('tab.analysis'):tr(prefix+'.'+id)
 if(prefix==='prop')return id+' · '+tr(DATA.links[current().id].find(e=>e.position===id).name)
 return ({
   recent:T('Последние варианты','Recent files'),scenes:T('Примеры','Examples'),screenshot:T('Снимок экрана','Screenshot'),
   windowshot:T('Снимок окна','Window snapshot'),copy:T('Копировать','Copy'),mathcad:T('Копировать для Mathcad','Copy for Mathcad'),
   slider:T('Ползунок по параметру…','Parameter slider…'),positions:T('Выбрать позицию','Select position'),
   openLoop:T('Размыкание','Open loop'),nonlinear:T('Нелинейность','Nonlinearity'),states:T('Состояния','States'),
   side:T('Рядом с…','Side by side…'),detach:T('Открепить вкладку','Detach tab'),restore:T('Вернуть все окна','Restore all windows'),
   metrics:T('Показатели','Metrics'),values:T('Значения','Values'),screen:T('Презентация','Presentation'),
   themes:T('Тема','Theme'),language:T('Язык','Language'),scale:T('Масштаб интерфейса','Interface scale'),
   mac:T('Меню macOS','macOS menu'),context:T('Справка по месту','Context help'),control:T('Справка по CONTROL','CONTROL help'),
   cli:T('Командная строка','Command line'),start:T('Стартовый экран','Start screen')
 })[a]||rich(tr('cmd.'+a))
}
function keyText(a){
 const binding=a.startsWith('tab:')?'Ctrl+'+(tabIds.indexOf(a.slice(4))+1):keys[a]||''
 if(!S.mac)return binding
 const special={focusScheme:'Ctrl+1',focusProperties:'Ctrl+2',focusValues:'Ctrl+3',
   redo:'⌘⇧Z',quit:'F10 / ⌘Q'}
 if(special[a])return special[a]
 if(['nextTab','prevTab','nextView','prevView','focusNext'].includes(a))return binding
 return binding.replaceAll('Ctrl+Shift+','⌘⇧').replaceAll('Ctrl+','⌘')
}
function item(a,label=cmd(a),on=false){
 return btn(a,`<span>${on?'✓ ':''}${label}</span><kbd>${keyText(a)}</kbd>`)
}
function group(key){
 return menus()[key].split(' ').filter(a=>!S.mac||!['about','quit'].includes(a)).map(a=>item(a,cmd(a),['grid','thick','marks','compat','auto','mac','nonlinear','screen','lock'].includes(a)&&!!S[a==='lock'?'locked':a])).join('')
}
function macbar(){
 return '<div class="mac">'+btn('macapp','ТАУ-4')+Object.keys(menus()).map(k=>btn('menu:'+k,cmd('menu:'+k))).join('')+'</div>'
}
let opener
function dialog(title,body,wide=false){
 if(!modal.open)opener=document.activeElement
 modal.className=wide?'wide':''
 modal.innerHTML=`<div class="caption"><h2 id="modal-title">${esc(title)}</h2>${tool('close','close',tr('cmd.close'))}</div><div class="body">${body}</div>`
 modal.setAttribute('aria-labelledby','modal-title')
 if(!modal.open)modal.showModal()
 modal.scrollTop=0
 focus('dialog .body button,dialog .body input')
}
function closeModal(){
 if(!modal.open)return
 modal.close()
 if(opener?.isConnected&&opener!==document.body)opener.focus()
 else if(document.activeElement===document.body)focus('header .primary')
}
function examples(){
 dialog(T('ТАУ-4 · Начало работы','TAU-4 · Start'),`<p>${T('Прототип Б • Записанные данные','Prototype B • Recorded data')}</p>`+
 ['delay','gain','fix','nine','compare'].map((key,i)=>item('scene:'+key,[title(4),title(5),T('Контур · ошибка ввода','Loop · input error'),T('Девять кривых','Nine curves'),T('Семь процессов','Seven responses')][i])).join('')+item('new')+item('open'))
}
function act(action,force=false,keyboard=false){
 const [a,k]=action.split(':')
 const list=(name,body,wide)=>dialog(name,'<div class="list">'+body+'</div>',wide)
 const setTab=id=>{
   S.tab=id;S.side=S.side===id?'':S.side;S.panel=''
   render(`nav [data-act="tab:${id}"]`)
 }
 if(['scene','quit','new'].includes(a)&&S.dirty&&!force){
   return dialog(T('Сохранить изменения?','Save changes?'),`<p>${title(current().id)}.json</p>${btn('saveThen:'+action,cmd('save'))}${btn('discard:'+action,T('Не сохранять','Discard'))}${btn('close',T('Отмена','Cancel'))}`)
 }
 switch(a){
 case 'menu':return k?list(cmd(action),group(k)):list(T('Меню','Menu'),Object.keys(menus()).map(id=>item('menu:'+id)).join('')+item('start'))
 case 'macapp':return list('ТАУ-4',item('about')+item('quit')+item('mac'))
 case 'scenes':case 'start':return examples()
 case 'presets':return list(title(current().id),variants.filter(v=>v.id===current().id).map(v=>item('value:'+v.A,'A = '+num(v.A)+' · '+(v.id===4?'τ':'K'),v.A===S.letters.A)).join(''))
 case 'states':return list(cmd('states'),Object.keys(signs).map(id=>item('state:'+id,signs[id]+' '+statusText(id),S.status===id)).join(''))
 case 'themes':return list(cmd(a),['light','dark','hc','system'].map((v,i)=>item('theme:'+v,cmd(['themeLight','themeDark','themeHc','themeSystem'][i]),S.theme===v)).join(''))
 case 'language':return list(cmd(a),item('lang:0','Русский')+item('lang:1','English'))
 case 'views':return list(tr('tab.'+S.tab),tabs[S.tab].map(v=>item('view:'+v,tr('view.'+v),v===view(S.tab))).join(''),S.tab==='analysis')
 case 'side':return list(cmd(a),tabIds.filter(id=>id!==S.tab).map(id=>item('beside:'+id,tr('tab.'+id),S.side===id)).join('')+item('removeSide',tr('cmd.close')))
 case 'series':return list(T('Варианты системы','System variants'),rows().map(r=>item('choose:'+r.key,seriesName(r),S.selected===r.key)).join(''))
 case 'actions':{
   const r=rows().find(row=>row.key===k)
   return list(seriesName(r),item('make:'+k,T('Сделать текущим','Make current'))+
     (r.family?item('removeFamily',T('Снять семейство целиком','Remove entire family')):item('drop:'+k,T('Снять снимок','Unpin'))))
 }
 case 'positions':return list(cmd(a),DATA.links[current().id].map(link=>item('prop:'+link.position)).join(''))
 case 'family':
   if(S.locked||S.bad||S.unsupported||S.open==='x'){
     closeModal()
     return notice(S.locked?cmd('lock'):T('Нужны параметры записанного варианта','Recorded variant settings required'),true)
   }
   return familyDialog()
 case 'applyFamily':return applyFamily()
 case 'shownProp':return props(k,selected().v)
 case 'prop':if(!modal.open&&document.activeElement===document.body)focus('.diagram');return props(k)
 case 'openLoop':return list(cmd(a),['h','x'].map(id=>item('loop:'+id,id,S.open===id)).join(''))
 case 'metrics':{
   const r=active()
   if(r.key==='now'&&['empty','error'].includes(S.status))return notice(statusText(S.status),true)
   return dialog(cmd(a),`<p>${seriesTitle(r)}</p>`+['nyquist','process','magnitude','poleZero'].map(id=>`<h2>${tr('view.'+id)}</h2>${allMetrics(r.v[id].metrics)}`).join('')+(r.v.minimum?'<h2>'+tr('tab.minimum')+'</h2>'+tableMarkup(r.v.minimum.tables[0]):'')+item('view:rootLocusK',T('Критический коэффициент · отдельный образец','Critical gain · separate sample')),true)
 }
 case 'focusScheme':case 'focusProperties':case 'focusValues':case 'focusNext':
   closeModal()
   return focusArea(['focusScheme','focusProperties','focusValues','focusNext'].indexOf(a))
 case 'options':case 'calcParams':return list(T('Параметры и просмотр','Settings and display'),item('positions')+item('swap',cmd('swap')+' · '+(S.swap?'N → R':'R → N'))+
   item('nonlinear',cmd('nonlinear'),S.nonlinear)+
   ['lock','compat','auto','states','themes','language','mac','start'].map(id=>item(id,cmd(id),!!S[id==='lock'?'locked':id])).join(''),true)
 case 'keys':return dialog(cmd(a),Object.keys(keys).concat(tabIds.map(id=>'tab:'+id)).map(id=>item(id)).join('')+
   `<p>${T('Ввод и переход','Input and navigation')} · Enter · Tab · Shift+Tab · Esc</p>
   <p>${T('Диаграмма и таблица','Diagram and table')} · ↑ ↓ ← → · Shift+← → · C · Backspace · Home</p>
   <p>${T('Масштаб','Scale')} · ${mod()}${T('колесо','wheel')} · F8 ${T('свободна','unassigned')}</p>`,true)
 case 'saveThen':case 'discard':
   if(a==='saveThen')act('save')
   return act(action.slice(action.indexOf(':')+1),true)
 }
 closeModal()
 if(S.locked&&['swap','nonlinear','loop','slider','compat'].includes(a))return notice(cmd('lock'),true)
 switch(a){
 case 'close':case 'dismiss':return
 case 'value':if(S.locked)return notice(cmd('lock'),true);return accept('A',k)
 case 'scene':return loadScene(k)
 case 'new':loadScene('delay');S.status='empty';break
 case 'quit':S.dirty=false;return examples()
 case 'screen':S.screen=!S.screen;S.panel='';return render($('.canvas')?'.canvas':'.sheet')
 case 'tab':return setTab(k)
 case 'prevView':case 'nextView':{
   const list=tabs[S.tab],i=list.indexOf(view(S.tab))
   if(list.length>1)return act('view:'+list[(i+(a==='nextView'?1:-1)+list.length)%list.length])
   return
 }
 case 'nextTab':case 'prevTab':return setTab(tabIds[(tabIds.indexOf(S.tab)+(a==='nextTab'?1:6))%7])
 case 'view':{
   const id=tabIds.find(t=>tabs[t].includes(k))
   S.view[id]=k;return setTab(id)
 }
 case 'tf':return setTab('system')
 case 'rootTable':return act('view:rootTable')
 case 'beside':S.side=k;break
 case 'removeSide':case 'restore':S.side='';return render('.heading [data-act="side"]')
 case 'left':S.left=!S.left;return render('footer [data-act="left"]')
 case 'right':
   if(tight()||S.screen)S.panel=S.panel?'':'open'
   else S.right=!S.right
   return render(S.panel?'#A':'footer [data-act="right"]')
 case 'values':case 'slider':case 'focus':
   S.right=true
   if(tight()||S.screen)S.panel='open'
   render('#'+(k||'A'));if(k)$('#'+k).select();return
 case 'choose':S.selected=k;return render('.studyDetails button')
 case 'select':return select(k,'row')
 case 'make':return restoreVariant(k)
 case 'expand':S.expanded=!S.expanded;break
 case 'removeFamily':
   recordChange()
   if(S.selected.startsWith('f'))S.selected='now'
   S.family=null;S.expanded=false;return render('.compare [data-act="family"]')
 case 'hold':{
   if(pinReason())return notice(pinReason(),true)
   recordChange()
   S.pinLoops[S.index]={...S.loops}
   S.colors[S.index]=[1,2,3,4,5,6,7,8].find(c=>!S.pins.some(i=>S.colors[i]===c))
   S.pins.unshift(S.index);break
 }
 case 'drop':{
   const i=S.pins.indexOf(Number(k))
   if(i<0)return
   recordChange()
   S.pins.splice(i,1)
   delete S.pinLoops[k]
   const next=String(S.pins[i]??S.pins[i-1]??'now')
   if(S.selected===k)S.selected=next
   return render(`.sample[data-act="select:${next}"]`)
 }
 case 'unhold':if(S.pins.length||S.family)recordChange();S.pins=[];S.pinLoops={};S.family=null;S.expanded=false;S.selected='now';break
 case 'recalc':case 'restart':case 'resume':return run(a==='resume',keyboard)
 case 'stopAll':Object.keys(S.jobs).forEach(stopJob);return render(keyboard?anchor():'header .primary')
 case 'stop':stopJob(view(S.tab));return render(keyboard?anchor():'header .primary')
 case 'state':
   stopJob(view(S.tab))
   if(k==='computing')return run()
   S.status=k
   if(k==='stale'&&!S.unsupported){
     const next=variants.find(v=>v.id===current().id&&v.A!==current().A&&!S.pins.includes(variants.indexOf(v)))
     S.letters.A=next?.A||'0.25'
     S.unsupported=!next
   }
   if(k==='ready'){S.letters={A:current().A,B:'0',C:'0',D:'0'};S.unsupported=false;S.loops[view(S.tab)]='h'}
   if(k==='error')notice(T('Ошибка расчёта · демонстрация состояния','Calculation error · state preview'),true)
   break
 case 'theme':S.theme=k;break
 case 'lang':S.lang=Number(k);break
 case 'lock':S.locked=!S.locked;break
 case 'mac':case 'grid':case 'circle':case 'auto':case 'thick':case 'marks':case 'fullTime':S[a]=!S[a];break
 case 'loop':
   if(S.open!==k){
     recordChange();stopJob(view(S.tab));S.loops[view(S.tab)]=k
     delete S.states[view(S.tab)]
   }
   break
 case 'swap':case 'nonlinear':case 'compat':
   recordChange();S[a]=!S[a];refreshModel();break
 case 'save':case 'saveAs':
   download('TAU-4-prototype.json','application/json',JSON.stringify({prototype:true,letters:S.letters,pins:S.pins,example:current().id,order:S.swap?'N':'R',open:S.loops,compat:S.compat,nonlinear:S.nonlinear}))
   S.dirty=false;break
 case 'undo':case 'redo':undoChange(a==='undo');break
 case 'picture':case 'export':return saveFigure()
 default:return dialog(cmd(action),'<p>'+T('Команда каркаса. В прототипе показаны место и клавиша.','Shell command. This prototype shows its location and shortcut.')+' '+keyText(action)+'</p>')
 }
 render()
}
