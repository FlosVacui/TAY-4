// Список меню `3.2. Команды оболочки остаются видимыми с объяснением.
function mod(){return S.mac?'⌘':'Ctrl+'}
function menus(){
 return {
   file:'new open openWindow recent scenes save saveAs picture export screenshot windowshot print quit',
   edit:'undo redo copy copyText copyLatex mathcad hold unhold',
   scheme:'swap tf slider lock positions openLoop nonlinear',
   study:tabIds.map(id=>'tab:'+id).join(' ')+' view:nyquist view:bode view:magnitude view:freqTable rootTable family limits',
   analysis:tabs.analysis.map(id=>'view:'+id).join(' '),
   calc:'recalc stop restart auto calcParams compat states',
   view:'side detach restore metrics values screen grid thick marks themes language scale mac',
   help:'context keys control cli saveLog about'
 }
}
const keys={new:'Ctrl+N',open:'Ctrl+O',save:'Ctrl+S',saveAs:'Ctrl+Shift+S',picture:'F7',export:'Shift+F7',
 screenshot:'F5',windowshot:'F6',print:'Ctrl+P',quit:'F10',undo:'Ctrl+Z',redo:'Ctrl+Y / Ctrl+Shift+Z',copy:'Ctrl+C',
 hold:'Ctrl+Shift+P',recalc:'F9 / Ctrl+R',stop:'Shift+Esc',screen:'F4',context:'F1',keys:'F2',control:'F3',
 focusScheme:'Alt+1',focusProperties:'Alt+2',focusValues:'Alt+3',focusNext:'Ctrl+F6',
 nextTab:'Ctrl+Tab',prevTab:'Ctrl+Shift+Tab',nextView:'Ctrl+PageDown',prevView:'Ctrl+PageUp',scale:'Ctrl+± / Ctrl+0',
 ...Object.fromEntries(['W','R','H','G','N','f','v','z','g'].map(l=>['prop:'+l,l==='g'?'Q':l.toUpperCase()]))}
function cmd(a){
 const [prefix,id]=a.split(':')
 if(['menu','tab','view'].includes(prefix))return prefix==='menu'&&id==='analysis'?tr('tab.analysis'):tr(prefix+'.'+id)
 if(prefix==='prop')return id+' · '+tr(DATA.links[current().id].find(e=>e.position===id).name)
 return ({
   recent:T('Последние варианты','Recent files'),scenes:T('Примеры','Examples'),screenshot:T('Снимок экрана','Screenshot'),
   windowshot:T('Снимок окна','Window snapshot'),copy:T('Копировать','Copy'),mathcad:T('Копировать для Mathcad','Copy for Mathcad'),
   slider:T('Ползунок по параметру…','Parameter slider…'),positions:T('Выбрать позицию','Select position'),
   openLoop:T('Размыкание','Open loop'),nonlinear:T('Нелинейность','Nonlinearity'),states:T('Состояния','States'),
   side:T('Рядом с…','Side by side…'),detach:T('Открепить вкладку','Detach tab'),restore:T('Вернуть все окна','Restore all windows'),
   metrics:T('Показатели','Metrics'),values:T('Значения','Values'),screen:T('Ширма','Presentation'),
   themes:T('Тема','Theme'),language:T('Язык','Language'),scale:T('Масштаб интерфейса','Interface scale'),
   mac:T('Меню macOS','macOS menu'),context:T('Справка по месту','Context help'),control:T('Справка по CONTROL','CONTROL help'),
   cli:T('Командная строка','Command line'),start:T('Стартовый экран','Start screen')
 })[a]||tr('cmd.'+a)
}
function keyText(a){
 const binding=a.startsWith('tab:')?'Ctrl+'+(tabIds.indexOf(a.slice(4))+1):keys[a]||''
 return S.mac?binding.replaceAll('Ctrl+','⌘').replaceAll('Alt+','⌥')+(a==='quit'?' / ⌘Q':''):binding
}
function item(a,label=cmd(a),on=false){
 return btn(a,`<span>${on?'✓ ':''}${label}</span><kbd>${keyText(a)}</kbd>`)
}
function group(key){
 return menus()[key].split(' ').filter(a=>!S.mac||!['about','quit'].includes(a)).map(a=>item(a,cmd(a),!!S[a])).join('')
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
 if(modal.open)modal.close()
 if(opener?.isConnected)opener.focus()
}
function examples(){
 dialog(T('ТАУ-4 · Начало работы','TAU-4 · Start'),`<p>${T('Прототип Б • Записанные данные','Prototype B • Recorded data')}</p>`+
 ['delay','gain','fix','nine','compare'].map((key,i)=>item('scene:'+key,[title(4),title(5),T('Контур · ошибка ввода','Loop · input error'),T('Девять кривых','Nine curves'),T('Семь процессов','Seven responses')][i])).join('')+item('new')+item('open'))
}
function act(action,force=false){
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
 case 'themes':return list(cmd(a),['light','dark','hc'].map((v,i)=>item('theme:'+v,cmd(['themeLight','themeDark','themeHc'][i]),S.theme===v)).join(''))
 case 'language':return list(cmd(a),item('lang:0','Русский')+item('lang:1','English'))
 case 'views':return list(tr('tab.'+S.tab),tabs[S.tab].map(v=>item('view:'+v,tr('view.'+v),v===view(S.tab))).join(''),S.tab==='analysis')
 case 'side':return list(cmd(a),tabIds.filter(id=>id!==S.tab).map(id=>item('beside:'+id,tr('tab.'+id),S.side===id)).join('')+item('removeSide',tr('cmd.close')))
 case 'positions':return list(cmd(a),DATA.links[current().id].map(link=>item('prop:'+link.position)).join(''))
 case 'prop':if(!modal.open&&document.activeElement===document.body)focus('.diagram');return props(k)
 case 'openLoop':return list(cmd(a),['h','x'].map(id=>item('loop:'+id,id,S.open===id)).join(''))
 case 'metrics':{
   const r=active()
   if(r.key==='now'&&['empty','error'].includes(S.status))return notice(statusText(S.status),true)
   return dialog(cmd(a),`<p>${seriesTitle(r)}</p>`+['nyquist','process','poleZero'].map(id=>`<h2>${tr('view.'+id)}</h2>${allMetrics(r.v[id].metrics)}`).join('')+item('view:rootLocusK',T('Критический коэффициент · отдельный образец','Critical gain · separate sample')),true)
 }
 case 'options':case 'calcParams':return list(T('Параметры и просмотр','Settings and display'),item('positions')+item('swap',cmd('swap')+' · '+(S.swap?'N → R':'R → N'))+
   item('nonlinear',cmd('nonlinear'),S.nonlinear)+item('openLoop',cmd('openLoop')+' · '+S.open)+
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
 case 'screen':S.screen=!S.screen;S.panel='';break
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
 case 'removeSide':case 'restore':S.side='';break
 case 'left':S.left=!S.left;break
 case 'right':
   if(tight()||S.screen)S.panel=S.panel?'':'open'
   else S.right=!S.right
   break
 case 'values':case 'slider':case 'focus':
   S.right=true
   if(tight()||S.screen)S.panel='open'
   render('#'+(k||'A'));if(k)$('#'+k).select();return
 case 'select':return select(k,'row')
 case 'hold':{
   if(!seriesTab())return notice(T('Закрепление доступно для Найквиста и процесса','Pinning is available for Nyquist and time response'),true)
   if(S.status!=='ready'||S.pins.length>=8)return notice(T('Закрепить можно готовый вариант при наличии места','A ready variant and an empty slot are required'),true)
   if(S.pins.includes(S.index))return notice(T('Этот вариант уже закреплён','Already pinned'))
   S.colors[S.index]=[1,2,3,4,5,6,7,8].find(c=>!S.pins.some(i=>S.colors[i]===c))
   S.pins.unshift(S.index);notice(T('Закреплено','Pinned')+' · '+short(current()));break
 }
 case 'drop':S.pins=S.pins.filter(i=>String(i)!==k);if(S.selected===k)S.selected='now';break
 case 'unhold':S.pins=[];S.selected='now';break
 case 'recalc':case 'restart':case 'resume':return run(a==='resume')
 case 'stop':if(S.status==='computing'){clearInterval(S.timer);S.status='partial'}break
 case 'state':
   clearInterval(S.timer)
   if(k==='computing')return run()
   S.status=k
   if(k==='stale'&&!S.unsupported){
     const next=variants.find(v=>v.id===current().id&&v.A!==current().A&&!S.pins.includes(variants.indexOf(v)))
     S.letters.A=next?.A||'0.25'
     S.unsupported=!next
   }
   if(k==='ready'){S.letters.A=current().A;S.unsupported=false;S.bad=''}
   if(k==='error')notice(T('Ошибка расчёта · демонстрация состояния','Calculation error · state preview'),true)
   break
 case 'theme':S.theme=k;break
 case 'lang':S.lang=Number(k);break
 case 'lock':S.locked=!S.locked;break
 case 'mac':case 'grid':case 'circle':case 'auto':case 'thick':case 'marks':case 'fullTime':S[a]=!S[a];break
 case 'swap':case 'nonlinear':case 'loop':case 'compat':
   if(a==='loop')S.open=k
   else S[a]=!S[a]
   accept('A',S.letters.A,false);break
 case 'save':case 'saveAs':
   download('TAU-4-prototype.json','application/json',JSON.stringify({prototype:true,letters:S.letters,pins:S.pins,example:current().id,order:S.swap?'N':'R',open:S.open,compat:S.compat,nonlinear:S.nonlinear}))
   S.dirty=false;break
 case 'undo':case 'redo':{
   if(!S.locked){
     const history=S.history.slice(),redo=S.redo.slice()
     const entry=(a==='undo'?history:redo).pop()
     if(entry){
       ;(a==='undo'?redo:history).push({...S.letters})
       S.letters=entry;accept('A',entry.A,false);S.history=history;S.redo=redo
     }
   }break
 }
 case 'picture':case 'export':return saveFigure()
 default:return dialog(cmd(action),'<p>'+T('Команда каркаса. В прототипе показаны место и клавиша.','Shell command. This prototype shows its location and shortcut.')+' '+keyText(action)+'</p>')
 }
 render()
}
