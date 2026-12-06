// Editor de documentos: texto (editable enriquecido), hojas de cálculo (con fórmulas) y presentaciones. Autoguarda cada 30 s.
(async()=>{
const KIND={text:'Documento de texto',sheet:'Hoja de cálculo',slides:'Presentación'},AUTO=30000;
let st,doc=null,dirty=false,busy=false,timer=null,sync=()=>{};
const home=$('#home'),ed=$('#ed'),state=$('#state');
const say=t=>{state.textContent=t};
try{st=await api('/api/office/status')}catch(e){toast(e.message,1);return}
if(!st.available){home.innerHTML='<div class="phero"><div><h2>Documentos</h2><p class="muted">Esta función necesita LibreOffice en el servidor y no se ha encontrado. Pídele al administrador que lo instale (por ejemplo <code>apt install libreoffice</code>) y reinicie SynapseBox.</p></div></div>';return}

// ---------- lista ----------
async function list(){
  const {docs}=await api('/api/office/docs');
  $('#list').innerHTML=docs.length?docs.map(d=>`<div class="dcard" data-id="${d.id}" tabindex="0"><b>${esc(d.name)}</b><small>${KIND[d.kind]} · .${esc(d.fmt)}</small><div class="row"><small>${when(d.updated)}</small><button class="btn ghost sm" data-del="${d.id}" aria-label="Eliminar"><svg class="i "><use href="/icons.svg#trash"/></svg></button></div></div>`).join(''):'<p class="muted">Aún no tienes documentos. Crea el primero con los botones de arriba.</p>';
}
$('#list').onclick=async e=>{
  const del=e.target.closest('[data-del]');
  if(del){e.stopPropagation();if(await yes('Eliminar documento','Se borrará el documento y el archivo generado en Documentos.')){try{await api('/api/office/docs/'+del.dataset.del,null,'DELETE');list()}catch(x){toast(x.message,1)}}return}
  const c=e.target.closest('[data-id]');if(c)open(c.dataset.id)};
home.querySelectorAll('[data-new]').forEach(b=>b.onclick=async()=>{
  const name=await ask('Nuevo — '+KIND[b.dataset.new],'Nombre',KIND[b.dataset.new]);if(!name)return;
  try{const r=await api('/api/office/docs',{kind:b.dataset.new,name});open(r.doc.id)}catch(x){toast(x.message,1)}});
$('#imp').onclick=async()=>{
  const p=await ask('Abrir archivo existente','Ruta en tu carpeta (docx, odt, rtf, txt, html, xlsx, ods, csv)','');if(!p)return;
  $('#msg').textContent='Convirtiendo…';
  try{const r=await api('/api/office/import',{path:p});$('#msg').textContent='';open(r.doc.id)}catch(x){$('#msg').textContent='';toast(x.message,1)}};

// ---------- guardado ----------
const mark=()=>{dirty=true;say('Cambios sin guardar')};
async function save(force){
  if(!doc||busy||(!dirty&&!force))return;busy=true;say('Guardando…');
  try{const r=await api('/api/office/docs/'+doc.id,{content:doc.content,name:$('#name').value.trim()||doc.name,fmt:$('#fmt').value},'PUT');
    doc.name=r.name;doc.fmt=r.fmt;$('#name').value=r.name;dirty=false;say('Guardado '+new Date().toLocaleTimeString()+' · Documentos/'+r.name+'.'+r.fmt)}
  catch(x){say('Error al guardar');toast(x.message,1)}finally{busy=false}}
$('#save').onclick=()=>save(true);
$('#name').oninput=$('#fmt').onchange=mark;
$('#back').onclick=async()=>{sync();await save();close()};
addEventListener('beforeunload',e=>{if(dirty){sync();e.preventDefault();e.returnValue='';try{fetch('/api/office/docs/'+doc.id,{method:'PUT',keepalive:true,headers:{'Content-Type':'application/json'},body:JSON.stringify({content:doc.content})})}catch{}}});
function close(){cleanup();clearInterval(timer);doc=null;dirty=false;say('');ed.hidden=true;home.hidden=false;list()}
$('#exp').onclick=async()=>{
  sync();await save();const f=st.formats[doc.kind];
  dialog('Exportar «'+esc(doc.name)+'»',`<label>Formato<select id="xf">${f.map(x=>`<option value="${x}">${x.toUpperCase()}</option>`).join('')}</select></label><label><input type="checkbox" id="xs"> Guardar la copia en mi carpeta Documentos en vez de descargarla</label><p class="muted">La conversión la hace LibreOffice y puede tardar unos segundos.</p>`,async d=>{
    const fm=$('#xf',d).value;
    if($('#xs',d).checked){try{const r=await api('/api/office/docs/'+doc.id+'/save-as',{format:fm});toast('Guardado en '+r.path)}catch(x){toast(x.message,1)}}
    else location.href='/api/office/docs/'+doc.id+'/export?format='+fm},'Exportar')};
async function open(id){
  try{doc=(await api('/api/office/docs/'+id)).doc}catch(x){toast(x.message,1);return}
  cleanup();ed.dataset.kind=doc.kind;home.hidden=true;ed.hidden=false;dirty=false;$('#name').value=doc.name;
  $('#fmt').innerHTML=st.formats[doc.kind].map(f=>`<option value="${f}"${f===doc.fmt?' selected':''}>.${f}</option>`).join('');
  say('');({text:textEd,sheet:sheetEd,slides:slidesEd})[doc.kind]();
  clearInterval(timer);timer=setInterval(()=>{sync();save()},AUTO)}

const sanitize=h=>{const t=new DOMParser().parseFromString('<body>'+h,'text/html');t.querySelectorAll('script,iframe,object,embed,link,meta,style,form,svg').forEach(n=>n.remove());t.body.querySelectorAll('*').forEach(n=>{for(const a of [...n.attributes])if(/^on/i.test(a.name)||/javascript:/i.test(a.value))n.removeAttribute(a.name)});return t.body.innerHTML};

// ---------- cinta de opciones (pestañas) ----------
let cleanup=()=>{};
function ribbon(tabs,first){
  const t=$('#tools');t.innerHTML=`<div class="rtabs">${tabs.map((x,i)=>`<button type="button" class="rtab${i===(first||0)?' on':''}" data-tab="${i}">${x[0]}</button>`).join('')}</div>${tabs.map((x,i)=>`<div class="rpanel" data-p="${i}"${i===(first||0)?'':' hidden'}>${x[1]}</div>`).join('')}`;
  t.onclick=e=>{const b=e.target.closest('[data-tab]');if(!b)return;t.querySelectorAll('.rtab').forEach(x=>x.classList.toggle('on',x===b));t.querySelectorAll('.rpanel').forEach(p=>p.hidden=p.dataset.p!==b.dataset.tab)}}
const grp=(name,h)=>`<div class="rg"><div class="rgi">${h}</div><small>${name}</small></div>`;
const bt=(id,t,title,cls='')=>`<button type="button" id="${id}" class="rb ${cls}" title="${title}">${t}</button>`;
const sbar=h=>{$('#sbar').innerHTML=h};

// ---------- texto (estilo Word) ----------
function textEd(){
  const sizes=[8,9,10,11,12,14,16,18,20,24,28,32,36,48,60,72];
  ribbon([['Inicio',
    grp('Deshacer',bt('u1','↶','Deshacer (Ctrl+Z)')+bt('u2','↷','Rehacer (Ctrl+Y)'))+
    grp('Fuente',`<div class="rrow"><select id="fn" title="Fuente">${['Calibri','Arial','Times New Roman','Courier New','Georgia','Verdana','Trebuchet MS','Liberation Sans','DejaVu Sans'].map(f=>`<option>${f}</option>`).join('')}</select><select id="fs" title="Tamaño">${sizes.map(n=>`<option${n===11?' selected':''}>${n}</option>`).join('')}</select></div><div class="rrow">${bt('b1','<b>N</b>','Negrita (Ctrl+B)')}${bt('b2','<i>K</i>','Cursiva (Ctrl+I)')}${bt('b3','<u>S</u>','Subrayado (Ctrl+U)')}${bt('b4','<s>ab</s>','Tachado')}${bt('b5','x²','Superíndice')}${bt('b6','x₂','Subíndice')}<label class="rb cl" title="Color de fuente">A<input type="color" id="fc" value="#c00000"></label><label class="rb cl" title="Resaltado" style="background:#ffff0044">ab<input type="color" id="bc" value="#ffff00"></label></div>`)+
    grp('Párrafo',`<div class="rrow">${bt('l1','• ≡','Lista con viñetas')}${bt('l2','1. ≡','Lista numerada')}${bt('l3','⇤','Reducir sangría')}${bt('l4','⇥','Aumentar sangría')}</div><div class="rrow">${bt('a1','⯇','Izquierda')}${bt('a2','≡','Centrar')}${bt('a3','⯈','Derecha')}${bt('a4','☰','Justificar')}</div>`)+
    grp('Estilos',`<select id="blk" class="wide"><option value="p">Normal</option><option value="h1">Título 1</option><option value="h2">Título 2</option><option value="h3">Título 3</option><option value="blockquote">Cita</option><option value="pre">Código</option></select>${bt('rf','Borrar formato','Quitar formato')}`)],
   ['Insertar',grp('Tablas',bt('tbl','▦ Tabla','Insertar tabla'))+grp('Ilustraciones',bt('img','🖼 Imagen','Insertar imagen (máx. 2 MB)'))+grp('Vínculos',bt('lnk','🔗 Enlace','Insertar enlace'))+grp('Páginas',bt('hr','― Línea','Línea horizontal')+bt('pb','⤓ Salto de página','Salto de página'))+grp('Símbolos',`<select id="sym"><option value="">Símbolo…</option>${'© ® ™ € £ ¥ § ° ± × ÷ ≠ ≤ ≥ ∞ → ← ↑ ↓ • ✓ ★'.split(' ').map(x=>`<option>${x}</option>`).join('')}</select>${bt('dt','Fecha','Insertar la fecha de hoy')}`)],
   ['Vista',grp('Zoom',`<input type="range" id="zm" min="50" max="200" value="100" step="10"><span id="zv">100%</span>`)+grp('Edición',bt('fnd','🔍 Buscar y reemplazar','Buscar y reemplazar'))]]);
  $('#body').innerHTML='<div class="desk"><div class="page" id="pg" contenteditable="true" spellcheck="true"></div></div>';
  const pg=$('#pg');pg.innerHTML=sanitize(doc.content.html||'<p><br></p>');
  const ex=(c,v)=>{pg.focus();document.execCommand(c,false,v);mark();stat()};
  const stat=()=>{const t=pg.innerText.trim();sbar(`<span>${t?t.split(/\s+/).length:0} palabras</span><span>${t.length} caracteres</span><span class="grow"></span><span>${$('#zv')?.textContent||'100%'}</span>`)};stat();
  sync=()=>{doc.content={html:pg.innerHTML}};pg.oninput=()=>{mark();stat()};
  document.execCommand('styleWithCSS',false,true);
  const cm={u1:'undo',u2:'redo',b1:'bold',b2:'italic',b3:'underline',b4:'strikeThrough',b5:'superscript',b6:'subscript',l1:'insertUnorderedList',l2:'insertOrderedList',l3:'outdent',l4:'indent',a1:'justifyLeft',a2:'justifyCenter',a3:'justifyRight',a4:'justifyFull',rf:'removeFormat',hr:'insertHorizontalRule'};
  const t=$('#tools');t.onmousedown=e=>{if(e.target.closest('button,label.rb'))e.preventDefault()};
  t.addEventListener('click',e=>{const b=e.target.closest('button.rb');if(b&&cm[b.id]){e.preventDefault();ex(cm[b.id])}});
  $('#blk').onchange=e=>ex('formatBlock',e.target.value);$('#fn').onchange=e=>ex('fontName',e.target.value);
  $('#fs').onchange=e=>{const pt=e.target.value;ex('fontSize','7');pg.querySelectorAll('span[style*="xxx-large"],font[size="7"]').forEach(n=>{n.removeAttribute('size');n.style.fontSize=pt+'pt'})};
  $('#fc').oninput=e=>ex('foreColor',e.target.value);$('#bc').oninput=e=>ex('hiliteColor',e.target.value);
  $('#lnk').onclick=async()=>{const u=await ask('Enlace','Dirección (https://…)','https://');if(u&&/^(https?:|mailto:)/i.test(u))ex('createLink',u)};
  $('#img').onclick=()=>{const f=document.createElement('input');f.type='file';f.accept='image/png,image/jpeg,image/gif,image/webp';f.onchange=()=>{const x=f.files[0];if(!x)return;if(x.size>2097152)return toast('La imagen no puede pasar de 2 MB',1);const r=new FileReader();r.onload=()=>ex('insertImage',r.result);r.readAsDataURL(x)};f.click()};
  $('#tbl').onclick=async()=>{const v=await ask('Tabla','Filas x columnas','3x3');const m=/^(\d{1,2})\s*[x×]\s*(\d{1,2})$/i.exec(v||'');if(!m)return;ex('insertHTML','<table>'+('<tr>'+'<td><br></td>'.repeat(+m[2])+'</tr>').repeat(+m[1])+'</table><p><br></p>')};
  $('#pb').onclick=()=>ex('insertHTML','<p style="page-break-before:always"><br></p>');
  $('#sym').onchange=e=>{if(e.target.value)ex('insertText',e.target.value);e.target.value=''};$('#dt').onclick=()=>ex('insertText',new Date().toLocaleDateString());
  $('#zm').oninput=e=>{pg.style.zoom=e.target.value/100;$('#zv').textContent=e.target.value+'%';stat()};
  $('#fnd').onclick=()=>dialog('Buscar y reemplazar','<label>Buscar<input class="input" id="fa"></label><label>Reemplazar por<input class="input" id="fb"></label>',d=>{const a=$('#fa',d).value,b=$('#fb',d).value;if(!a)return;let n=0;const w=document.createTreeWalker(pg,NodeFilter.SHOW_TEXT);for(let t;t=w.nextNode();)if(t.data.includes(a)){n+=t.data.split(a).length-1;t.data=t.data.split(a).join(b)}toast(n+' reemplazos');if(n){mark();stat()}},'Reemplazar todo');
  pg.onkeydown=e=>{if((e.ctrlKey||e.metaKey)&&e.key==='s'){e.preventDefault();sync();save(true)}};
  pg.onpaste=e=>{const h=e.clipboardData.getData('text/html');if(h){e.preventDefault();document.execCommand('insertHTML',false,sanitize(h))}}}

const cn=n=>{let s='';for(n++;n>0;n=Math.floor((n-1)/26))s=String.fromCharCode(65+(n-1)%26)+s;return s};
const ci=s=>[...s].reduce((a,c)=>a*26+c.charCodeAt(0)-64,0)-1;
function calc(rows,cache,r,c,depth){ // evalúa la celda (r,c); admite + - * / ^ & comparaciones, rangos y funciones
  const key=r+','+c;if(cache.has(key))return cache.get(key);
  const raw=String(rows[r]?.[c]??'');let v;
  if(raw[0]!=='='||raw.length<2){v=raw.trim()!==''&&!isNaN(raw)?+raw:raw}
  else if(depth>50)v='#CICLO';
  else{try{v=run(raw.slice(1),(rr,cc)=>calc(rows,cache,rr,cc,depth+1),rows.length)}catch(e){v='#ERR'}}
  cache.set(key,v);return v}
function run(src,cell,nrows){
  const T=[],re=/\s*(?:(\d+\.?\d*)|("(?:[^"]|"")*")|(\$?[A-Za-z]{1,3}\$?\d+(?::\$?[A-Za-z]{1,3}\$?\d+)?)|([A-Za-z][A-Za-z0-9.]*)(?=\()|(<>|<=|>=|[-+*\/^&=<>(),;%])|(TRUE|FALSE))/giy;
  let m,p=0;re.lastIndex=0;while(p<src.length&&(m=re.exec(src))){p=re.lastIndex;if(m[1]!==undefined)T.push(['n',+m[1]]);else if(m[2])T.push(['s',m[2].slice(1,-1).replace(/""/g,'"')]);else if(m[3])T.push(['r',m[3]]);else if(m[4])T.push(['f',m[4].toUpperCase()]);else if(m[6])T.push(['n',m[6].toUpperCase()==='TRUE']);else T.push(['o',m[5]])}
  if(src.slice(p).trim())throw Error('x');
  let i=0;const pk=()=>T[i],nx=()=>T[i++],isO=o=>pk()&&pk()[0]==='o'&&pk()[1]===o;
  const ref=s=>{const a=s.replace(/\$/g,'').split(':'),pt=x=>{const q=/^([A-Za-z]+)(\d+)$/.exec(x);return[+q[2]-1,ci(q[1].toUpperCase())]},[r1,c1]=pt(a[0]);if(!a[1])return cell(r1,c1);const[r2,c2]=pt(a[1]),o=[];for(let r=Math.min(r1,r2);r<=Math.max(r1,r2)&&r<2000;r++)for(let c=Math.min(c1,c2);c<=Math.max(c1,c2)&&c<200;c++)o.push(cell(r,c));return o};
  const flat=a=>a.flat(Infinity),nums=a=>flat(a).filter(x=>typeof x==='number'),num=x=>{if(Array.isArray(x))x=x[0];if(x===''||x==null)return 0;const n=+x;if(isNaN(n))throw Error('v');return n};
  const F={SUM:a=>nums(a).reduce((s,x)=>s+x,0),AVERAGE:a=>{const n=nums(a);return n.length?F.SUM(a)/n.length:'#DIV/0'},MIN:a=>Math.min(...nums(a)),MAX:a=>Math.max(...nums(a)),COUNT:a=>nums(a).length,COUNTA:a=>flat(a).filter(x=>x!=='').length,PRODUCT:a=>nums(a).reduce((s,x)=>s*x,1),
    ABS:a=>Math.abs(num(a[0])),SQRT:a=>Math.sqrt(num(a[0])),ROUND:a=>{const d=10**(a[1]?num(a[1]):0);return Math.round(num(a[0])*d)/d},INT:a=>Math.floor(num(a[0])),MOD:a=>num(a[0])%num(a[1]),POWER:a=>num(a[0])**num(a[1]),
    IF:a=>a[0]&&a[0]!=='0'?a[1]:(a[2]??false),AND:a=>flat(a).every(Boolean),OR:a=>flat(a).some(Boolean),NOT:a=>!a[0],CONCAT:a=>flat(a).join(''),LEN:a=>String(a[0]).length,UPPER:a=>String(a[0]).toUpperCase(),LOWER:a=>String(a[0]).toLowerCase(),PI:()=>Math.PI};
  const cmp=()=>{let l=cat();while(pk()&&pk()[0]==='o'&&['=','<>','<','>','<=','>='].includes(pk()[1])){const o=nx()[1],r=cat();const[x,y]=[l,r].map(v=>typeof v==='number'?v:isNaN(v)||v===''?v:+v);l=o==='='?x==y:o==='<>'?x!=y:o==='<'?x<y:o==='>'?x>y:o==='<='?x<=y:x>=y}return l},
    cat=()=>{let l=add();while(isO('&')){nx();l=''+l+add()}return l},
    add=()=>{let l=mul();while(isO('+')||isO('-')){const o=nx()[1],r=mul();l=o==='+'?num(l)+num(r):num(l)-num(r)}return l},
    mul=()=>{let l=pw();while(isO('*')||isO('/')){const o=nx()[1],r=pw();if(o==='*')l=num(l)*num(r);else{if(num(r)===0)return'#DIV/0';l=num(l)/num(r)}}return l},
    pw=()=>{let l=un();while(isO('^')){nx();l=num(l)**num(un())}return l},
    un=()=>{if(isO('-')){nx();return-num(un())}if(isO('+')){nx();return un()}let v=pr();while(isO('%')){nx();v=num(v)/100}return v},
    pr=()=>{const t=nx();if(!t)throw Error('x');if(t[0]==='n'||t[0]==='s')return t[1];if(t[0]==='r')return ref(t[1]);
      if(t[0]==='f'){if(!F[t[1]])throw Error('f');nx();const a=[];if(!isO(')'))for(;;){a.push(cmp());if(isO(',')||isO(';')){nx();continue}break}if(!isO(')'))throw Error('x');nx();return F[t[1]](a)}
      if(t[1]==='('){const v=cmp();if(!isO(')'))throw Error('x');nx();return v}throw Error('x')};
  const v=cmp();if(i<T.length)throw Error('x');const o=Array.isArray(v)?v[0]:v;return typeof o==='number'&&!isFinite(o)?'#NUM':typeof o==='number'?Math.round(o*1e10)/1e10:o===true?'VERDADERO':o===false?'FALSO':o}
// ---------- hoja de cálculo (estilo Excel) ----------
function sheetEd(){
  const c=doc.content;c.styles=c.styles||{};for(const k of c.bold||[])c.styles[k]={...(c.styles[k]||{}),b:1};delete c.bold;
  const rows=c.rows,W=()=>rows[0].length;let A=[0,0],B=[0,0],ed=null,undo=[],redo=[],drag=false,cache=new Map(),cells=new Map();
  ribbon([['Inicio',
    grp('Deshacer',bt('u1','↶','Deshacer (Ctrl+Z)')+bt('u2','↷','Rehacer (Ctrl+Y)'))+
    grp('Fuente',`<div class="rrow">${bt('b1','<b>N</b>','Negrita (Ctrl+B)')}${bt('b2','<i>K</i>','Cursiva (Ctrl+I)')}${bt('b3','<u>S</u>','Subrayado (Ctrl+U)')}<label class="rb cl" title="Color de fuente">A<input type="color" id="fc" value="#c00000"></label><label class="rb cl" title="Color de relleno">▧<input type="color" id="bc" value="#ffff00"></label></div>`)+
    grp('Alineación',bt('a1','⯇','Izquierda')+bt('a2','≡','Centrar')+bt('a3','⯈','Derecha'))+
    grp('Celdas',bt('ir','+ Fila','Insertar fila encima')+bt('ic','+ Columna','Insertar columna a la izquierda')+bt('dr','− Fila','Eliminar fila')+bt('dc','− Columna','Eliminar columna'))+
    grp('Edición',bt('cl','Borrar todo','Borrar contenido y formato')+bt('cf','Borrar formato','Quitar solo el formato'))],
   ['Fórmulas',grp('Biblioteca',bt('sm','Σ Autosuma','Suma las celdas de arriba o la selección')+`<select id="fnc"><option value="">ƒx Insertar función…</option>${['SUM','AVERAGE','MIN','MAX','COUNT','COUNTA','PRODUCT','ROUND','ABS','SQRT','INT','MOD','POWER','IF','AND','OR','NOT','CONCAT','LEN','UPPER','LOWER','PI'].map(f=>`<option>${f}</option>`).join('')}</select>`)],
   ['Datos',grp('Ordenar',bt('sa','A→Z','Ordenar la columna de menor a mayor')+bt('sd','Z→A','Ordenar la columna de mayor a menor'))]]);
  $('#body').innerHTML=`<div class="fbar"><span class="nbox" id="addr">A1</span><span class="fxl">ƒx</span><input class="input" id="fx" autocomplete="off" placeholder="Valor o fórmula, por ejemplo =SUM(A1:A5)"></div><div class="gridw" id="gw" tabindex="0"><table class="sg" id="sg"></table><input class="ce" id="ce" hidden autocomplete="off"></div><div class="stabs"><span class="stab on">Hoja1</span></div>`;
  const gw=$('#gw'),sg=$('#sg'),ce=$('#ce'),fx=$('#fx');
  const rng=()=>[Math.min(A[0],B[0]),Math.min(A[1],B[1]),Math.max(A[0],B[0]),Math.max(A[1],B[1])];
  const cn_=n=>cn(n),key=(r,k)=>r+','+k,sty=(r,k)=>c.styles[key(r,k)]||{};
  const snap=()=>{undo.push(JSON.stringify([rows,c.styles]));if(undo.length>60)undo.shift();redo=[]};
  const restore=j=>{const [r,s]=JSON.parse(j);rows.length=0;rows.push(...r);c.styles=doc.content.styles=s;draw();mark()};
  const val=(r,k)=>calc(rows,cache,r,k,0);
  function paint(td,r,k){const s=sty(r,k),v=val(r,k);td.textContent=v===undefined?'':String(v);const st=td.style;st.fontWeight=s.b?'700':'';st.fontStyle=s.i?'italic':'';st.textDecoration=s.u?'underline':'';st.background=s.bg||'';st.color=s.fg||'';st.textAlign={l:'left',c:'center',r:'right'}[s.a]||(typeof v==='number'?'right':'')}
  function refresh(){cache=new Map();for(const [id,td] of cells){const [r,k]=id.split(',');paint(td,+r,+k)}}
  function draw(){
    cache=new Map();cells=new Map();const w=W();
    sg.innerHTML=`<thead><tr><th class="corner"></th>${Array.from({length:w},(_,i)=>`<th data-ch="${i}">${cn_(i)}</th>`).join('')}</tr></thead><tbody>${rows.map((r,ri)=>`<tr><th data-rh="${ri}">${ri+1}</th>${Array.from({length:w},(_,k)=>`<td data-r="${ri}" data-c="${k}"></td>`).join('')}</tr>`).join('')}</tbody>`;
    sg.querySelectorAll('td').forEach(td=>{const r=+td.dataset.r,k=+td.dataset.c;cells.set(key(r,k),td);paint(td,r,k)});mark_sel()}
  let prev=[];
  function mark_sel(){
    for(const t of prev)t.classList.remove('sel','act');prev=[];sg.querySelectorAll('th.on').forEach(t=>t.classList.remove('on'));
    const [r1,c1,r2,c2]=rng();for(let r=r1;r<=r2;r++)for(let k=c1;k<=c2;k++){const t=cells.get(key(r,k));if(t){t.classList.add('sel');prev.push(t)}}
    const a=cells.get(key(A[0],A[1]));if(a){a.classList.add('act');a.classList.remove('sel');prev.push(a)}
    for(let k=c1;k<=c2;k++)sg.querySelector(`th[data-ch="${k}"]`)?.classList.add('on');for(let r=r1;r<=r2;r++)sg.querySelector(`th[data-rh="${r}"]`)?.classList.add('on');
    $('#addr').textContent=(r1===r2&&c1===c2)?cn_(A[1])+(A[0]+1):cn_(c1)+(r1+1)+':'+cn_(c2)+(r2+1);fx.value=rows[A[0]][A[1]]??'';
    // barra de estado: promedio, recuento y suma de la selección
    const nums=[];for(let r=r1;r<=r2;r++)for(let k=c1;k<=c2;k++){const v=val(r,k);if(typeof v==='number')nums.push(v)}
    sbar(nums.length>1||(r1!==r2||c1!==c2)?`<span>Promedio: ${nums.length?Math.round(nums.reduce((s,x)=>s+x,0)/nums.length*1e4)/1e4:0}</span><span>Recuento: ${nums.length}</span><span>Suma: ${Math.round(nums.reduce((s,x)=>s+x,0)*1e6)/1e6}</span>`:'<span>Listo</span>');
    if(a){const t=a.getBoundingClientRect(),g=gw.getBoundingClientRect();if(t.bottom>g.bottom)gw.scrollTop+=t.bottom-g.bottom+4;if(t.top<g.top+28)gw.scrollTop-=g.top+28-t.top;if(t.right>g.right)gw.scrollLeft+=t.right-g.right+4;if(t.left<g.left+48)gw.scrollLeft-=g.left+48-t.left}}
  const sel=(r,k,ext)=>{r=Math.max(0,Math.min(rows.length-1,r));k=Math.max(0,Math.min(W()-1,k));if(ext)B=[r,k];else{A=[r,k];B=[r,k]}mark_sel()};
  const set=(r,k,v)=>{if((rows[r][k]??'')!==v){rows[r][k]=v;mark()}};
  // edición en la propia celda: un único campo flotante (así la hoja es fluida aunque tenga muchas celdas)
  function edit(start){
    const td=cells.get(key(A[0],A[1]));if(!td)return;const gr=gw.getBoundingClientRect(),tr=td.getBoundingClientRect();
    ce.style.left=(tr.left-gr.left+gw.scrollLeft)+'px';ce.style.top=(tr.top-gr.top+gw.scrollTop)+'px';ce.style.width=Math.max(tr.width,120)+'px';ce.style.height=tr.height+'px';
    ce.value=start!==undefined?start:(rows[A[0]][A[1]]??'');ce.hidden=false;ed=[A[0],A[1]];ce.focus();if(start===undefined)ce.select()}
  function commit(move){if(!ed)return;const [r,k]=ed;ed=null;const v=ce.value;ce.hidden=true;if((rows[r][k]??'')!==v){snap();set(r,k,v)}refresh();gw.focus();if(move)sel(A[0]+move[0],A[1]+move[1]);else mark_sel()}
  ce.onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();commit([e.shiftKey?-1:1,0])}else if(e.key==='Tab'){e.preventDefault();commit([0,e.shiftKey?-1:1])}else if(e.key==='Escape'){ed=null;ce.hidden=true;gw.focus()}e.stopPropagation()};
  ce.oninput=()=>{fx.value=ce.value};ce.onblur=()=>{if(ed)commit()};
  fx.oninput=()=>{};fx.onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();snap();set(A[0],A[1],fx.value);refresh();mark_sel();gw.focus()}};
  sg.onmousedown=e=>{const td=e.target.closest('td'),th=e.target.closest('th');
    if(td){if(ed)commit();sel(+td.dataset.r,+td.dataset.c,e.shiftKey);drag=true;gw.focus();e.preventDefault()}
    else if(th&&th.dataset.ch!==undefined){A=[0,+th.dataset.ch];B=[rows.length-1,+th.dataset.ch];mark_sel()}
    else if(th&&th.dataset.rh!==undefined){A=[+th.dataset.rh,0];B=[+th.dataset.rh,W()-1];mark_sel()}};
  sg.onmouseover=e=>{if(!drag)return;const td=e.target.closest('td');if(td){B=[+td.dataset.r,+td.dataset.c];mark_sel()}};
  const up=()=>{drag=false};addEventListener('mouseup',up);
  sg.ondblclick=e=>{if(e.target.closest('td'))edit()};
  const fmt=f=>{snap();const [r1,c1,r2,c2]=rng();for(let r=r1;r<=r2;r++)for(let k=c1;k<=c2;k++){const s={...sty(r,k)};f(s);if(Object.values(s).some(Boolean))c.styles[key(r,k)]=s;else delete c.styles[key(r,k)]}mark();refresh();mark_sel()};
  const tog=p=>{const [r1,c1]=rng(),on=!sty(r1,c1)[p];fmt(s=>{s[p]=on?1:0})};
  const clearR=(styles)=>{snap();const [r1,c1,r2,c2]=rng();for(let r=r1;r<=r2;r++)for(let k=c1;k<=c2;k++){if(!styles)rows[r][k]='';delete c.styles[key(r,k)]}mark();refresh();mark_sel()};
  const colRows=()=>{const k=A[1];return rows.map((_,i)=>i).filter(i=>rows[i][k]!=='')};
  const mv=(d)=>{const o={};for(const [k,v] of Object.entries(c.styles)){const [r,kk]=k.split(',').map(Number);const n=d(r,kk);if(n)o[n[0]+','+n[1]]=v}c.styles=doc.content.styles=o};
  const doUndo=(a,b)=>{if(!a.length)return;b.push(JSON.stringify([rows,c.styles]));restore(a.pop())};
  const act={u1:()=>doUndo(undo,redo),u2:()=>doUndo(redo,undo),b1:()=>tog('b'),b2:()=>tog('i'),b3:()=>tog('u'),a1:()=>fmt(s=>{s.a='l'}),a2:()=>fmt(s=>{s.a='c'}),a3:()=>fmt(s=>{s.a='r'}),cl:()=>clearR(false),cf:()=>clearR(true),
    ir:()=>{snap();rows.splice(A[0],0,Array(W()).fill(''));mv((r,k)=>[r>=A[0]?r+1:r,k]);mark();draw()},ic:()=>{snap();rows.forEach(r=>r.splice(A[1],0,''));mv((r,k)=>[r,k>=A[1]?k+1:k]);mark();draw()},
    dr:()=>{if(rows.length>1){snap();rows.splice(A[0],1);mv((r,k)=>r===A[0]?null:[r>A[0]?r-1:r,k]);mark();draw();sel(Math.min(A[0],rows.length-1),A[1])}},dc:()=>{if(W()>1){snap();rows.forEach(r=>r.splice(A[1],1));mv((r,k)=>k===A[1]?null:[r,k>A[1]?k-1:k]);mark();draw();sel(A[0],Math.min(A[1],W()-1))}},
    sm:()=>{const [r1,c1,r2,c2]=rng();let f;if(r1===r2&&c1===c2){let r=A[0]-1;while(r>=0&&typeof val(r,A[1])==='number')r--;if(r===A[0]-1)return toast('No hay números encima para sumar',1);f=`=SUM(${cn_(A[1])}${r+2}:${cn_(A[1])}${A[0]})`;snap();set(A[0],A[1],f)}else{snap();const rr=r2+1<rows.length?r2+1:r2,kk=c1;f=`=SUM(${cn_(c1)}${r1+1}:${cn_(c2)}${r2+1})`;set(rr,kk,f);A=[rr,kk];B=A}refresh();mark_sel()},
    sa:()=>sort(1),sd:()=>sort(-1)};
  function sort(dir){snap();const k=A[1],ix=colRows(),data=ix.map(i=>({r:rows[i],s:Object.fromEntries(rows[i].map((_,j)=>[j,c.styles[key(i,j)]]))})),cache2=new Map();
    const v=i=>calc(rows,cache2,i,k,0);const order=ix.map((i,n)=>[i,n]).sort((a,b)=>{const x=v(a[0]),y=v(b[0]);return dir*(typeof x==='number'&&typeof y==='number'?x-y:String(x).localeCompare(String(y)))}).map(o=>o[1]);
    ix.forEach((dst,n)=>{const d=data[order[n]];rows[dst]=d.r;for(let j=0;j<W();j++){if(d.s[j])c.styles[key(dst,j)]=d.s[j];else delete c.styles[key(dst,j)]}});mark();draw()}
  $('#tools').addEventListener('click',e=>{const b=e.target.closest('button.rb');if(b&&act[b.id]){e.preventDefault();act[b.id]();gw.focus()}});
  $('#tools').onmousedown=e=>{if(e.target.closest('button'))e.preventDefault()};
  $('#fc').oninput=e=>fmt(s=>{s.fg=e.target.value});$('#bc').oninput=e=>fmt(s=>{s.bg=e.target.value});
  $('#fnc').onchange=e=>{const f=e.target.value;e.target.value='';if(!f)return;edit('='+f+'(')};
  // teclado: flechas, Enter/F2, escribir para sustituir, Suprimir, copiar/pegar con tabuladores (compatible con Excel y LibreOffice)
  gw.onkeydown=e=>{
    if(ed)return;const m=e.ctrlKey||e.metaKey,k=e.key;
    if(m&&k.toLowerCase()==='s'){e.preventDefault();save(true);return}
    if(m&&k.toLowerCase()==='z'){e.preventDefault();act.u1();return}if(m&&k.toLowerCase()==='y'){e.preventDefault();act.u2();return}
    if(m&&k.toLowerCase()==='b'){e.preventDefault();act.b1();return}if(m&&k.toLowerCase()==='i'){e.preventDefault();act.b2();return}if(m&&k.toLowerCase()==='u'){e.preventDefault();act.b3();return}
    if(m&&k.toLowerCase()==='a'){e.preventDefault();A=[0,0];B=[rows.length-1,W()-1];mark_sel();return}
    if(m)return;
    const d={ArrowDown:[1,0],ArrowUp:[-1,0],ArrowLeft:[0,-1],ArrowRight:[0,1],Tab:[0,e.shiftKey?-1:1],Enter:[e.shiftKey?-1:1,0]}[k];
    if(d){e.preventDefault();if(k==='Enter'&&!e.shiftKey&&false)return;const base=e.shiftKey&&k.startsWith('Arrow')?B:A;sel(base[0]+d[0],base[1]+d[1],e.shiftKey&&k.startsWith('Arrow'));return}
    if(k==='F2'){e.preventDefault();edit();return}
    if(k==='Delete'||k==='Backspace'){e.preventDefault();clearR(true);return}
    if(k.length===1&&!e.altKey){e.preventDefault();edit(k)}};
  gw.addEventListener('copy',e=>{if(ed)return;const [r1,c1,r2,c2]=rng(),o=[];for(let r=r1;r<=r2;r++){const l=[];for(let k=c1;k<=c2;k++)l.push(String(val(r,k)??''));o.push(l.join('\t'))}e.clipboardData.setData('text/plain',o.join('\n'));e.preventDefault()});
  gw.addEventListener('cut',e=>{if(ed)return;const [r1,c1,r2,c2]=rng(),o=[];for(let r=r1;r<=r2;r++){const l=[];for(let k=c1;k<=c2;k++)l.push(String(val(r,k)??''));o.push(l.join('\t'))}e.clipboardData.setData('text/plain',o.join('\n'));e.preventDefault();clearR(false)});
  gw.addEventListener('paste',e=>{if(ed)return;const t=e.clipboardData.getData('text/plain');if(!t)return;e.preventDefault();snap();
    const lines=t.replace(/\r/g,'').replace(/\n$/,'').split('\n');lines.forEach((l,i)=>l.split('\t').forEach((v,j)=>{const r=A[0]+i,k=A[1]+j;while(r>=rows.length)rows.push(Array(W()).fill(''));if(k<W())rows[r][k]=v}));mark();draw()});
  cleanup=()=>{removeEventListener('mouseup',up);cleanup=()=>{}};
  sync=()=>{doc.content.styles=c.styles};draw();sel(0,0);gw.focus()}

// ---------- presentaciones (estilo PowerPoint) ----------
const PT=0.0352778; // 1 pt en cm
function slideEl(s,u,edit,th,LAY,onEdit){
  const L=LAY[s.layout]||LAY.content,sec=!!L.sec,el=document.createElement('div');
  el.className='slide';el.style.cssText=`width:${28*u}px;height:${15.75*u}px;background:${sec?th.accent:th.bg};font-family:'${th.font}',sans-serif`;
  const D={top:[0,0,28,.6],left:[0,0,.7,15.75],bottom:[0,15.1,28,.65]}[th.deco];
  if(D&&!sec){const d=document.createElement('div');d.style.cssText=`position:absolute;left:${D[0]*u}px;top:${D[1]*u}px;width:${D[2]*u}px;height:${D[3]*u}px;background:${th.accent}`;el.append(d)}
  const box=(g,field,role)=>{const d=document.createElement('div');d.className='sf'+(g.b?' sfb':'');
    d.style.cssText=`left:${g.x*u}px;top:${g.y*u}px;width:${g.w*u}px;height:${g.h*u}px;font-size:${g.pt*PT*u}px;padding:${.2*u}px;text-align:${g.al==='c'?'center':'left'};color:${role==='w'?'#fff':role==='t'?th.title:th.text};font-weight:${g.b?700:400};justify-content:${field==='title'?'center':'flex-start'}`;
    const v=String(s[field]||'');
    if(edit){d.contentEditable='plaintext-only';if(d.contentEditable!=='plaintext-only')d.contentEditable='true';d.textContent=v;d.dataset.ph=field==='title'?'Haz clic para añadir título':'Haz clic para añadir texto';d.oninput=()=>{onEdit(field,d.innerText.replace(/\n$/,''))}}
    else d.innerHTML=v.split(/\n/).filter(l=>l.trim()).map(l=>`<div>${esc(g.bul?'• '+l.replace(/^\s*[-•*]\s*/,''):l)}</div>`).join('');
    el.append(d)};
  box(L.t,'title',sec?'w':'t');if(L.b)box(L.b,'body','x');if(L.c)box(L.c,'body2','x');return el}
function slidesEd(){
  const c=doc.content;c.theme=c.theme||'clasico';if(!c.slides.length)c.slides.push({layout:'title',title:'',body:''});
  const TH=st.themes||[],LAY=st.layouts||{};let n=0;
  const thm=()=>TH.find(t=>t.id===c.theme)||TH[0];
  const layOpts=Object.entries(LAY).map(([k,v])=>`<option value="${k}">${esc(v.name)}</option>`).join('');
  ribbon([['Inicio',
    grp('Diapositivas',bt('sn','＋ Nueva','Nueva diapositiva')+`<select id="nl" title="Disposición de la diapositiva nueva">${layOpts}</select>`+bt('sc','⧉ Duplicar','Duplicar')+bt('sx','🗑 Eliminar','Eliminar'))+
    grp('Orden',bt('su','↑ Subir','Mover arriba')+bt('sdn','↓ Bajar','Mover abajo'))+
    grp('Disposición',`<select id="ly" title="Disposición de esta diapositiva">${layOpts}</select>`)+
    grp('Presentar',bt('pr','▶ Desde el principio','Presentación a pantalla completa (Esc para salir)')+bt('pc','▶ Desde esta','Presentar desde la diapositiva actual'))],
   ['Diseño',grp('Temas',`<div class="themes">${TH.map(t=>`<button type="button" class="thm" data-th="${t.id}" title="${esc(t.name)}"><span class="thp" style="background:${t.bg};color:${t.title};font-family:'${t.font}'"><i style="background:${t.accent}"></i>Aa</span><small>${esc(t.name)}</small></button>`).join('')}</div>`)]]);
  $('#body').innerHTML='<div class="sw"><div class="sll" id="sl"></div><div class="scan" id="sc2"><div id="cv"></div><p class="muted">Haz clic en el texto para escribir. Una línea por viñeta. Los diseños están en la pestaña «Diseño».</p></div></div>';
  const S=()=>c.slides;
  const thumbs=()=>{const sl=$('#sl');sl.innerHTML='';S().forEach((s,i)=>{const w=document.createElement('div');w.className='sli'+(i===n?' on':'');const num=document.createElement('span');num.textContent=i+1;w.append(num,slideEl(s,150/28,false,thm(),LAY));w.onclick=()=>{n=i;all()};sl.append(w)})};
  const canvas=()=>{const cv=$('#cv'),W=Math.min($('#sc2').clientWidth-8||800,980);cv.innerHTML='';cv.append(slideEl(S()[n],W/28,true,thm(),LAY,(f,v)=>{S()[n][f]=v;mark();const t=$('#sl .sli.on');if(t){const nw=slideEl(S()[n],150/28,false,thm(),LAY);t.replaceChild(nw,t.lastChild)}}));$('#ly').value=S()[n].layout||'content';sbar(`<span>Diapositiva ${n+1} de ${S().length}</span><span class="grow"></span><span>Tema: ${esc(thm().name)}</span>`)};
  const all=()=>{thumbs();canvas()};
  const add=(s)=>{S().splice(n+1,0,s);n++;mark();all()};
  const act={sn:()=>add({layout:$('#nl').value,title:'',body:'',body2:''}),sc:()=>add({...S()[n]}),sx:()=>{if(S().length>1){S().splice(n,1);n=Math.max(0,n-1);mark();all()}},
    su:()=>{if(n>0){[S()[n-1],S()[n]]=[S()[n],S()[n-1]];n--;mark();all()}},sdn:()=>{if(n<S().length-1){[S()[n+1],S()[n]]=[S()[n],S()[n+1]];n++;mark();all()}},pr:()=>show(0),pc:()=>show(n)};
  $('#tools').addEventListener('click',e=>{const b=e.target.closest('button.rb');if(b&&act[b.id])act[b.id]();const t=e.target.closest('[data-th]');if(t){c.theme=t.dataset.th;mark();all();$('#tools').querySelectorAll('.thm').forEach(x=>x.classList.toggle('on',x===t))}});
  $('#nl').value='content';$('#ly').onchange=e=>{S()[n].layout=e.target.value;mark();all()};
  $('#tools').querySelector(`[data-th="${c.theme}"]`)?.classList.add('on');
  const rs=()=>{if(!ed.hidden&&doc?.kind==='slides')canvas()};addEventListener('resize',rs);
  // modo presentación a pantalla completa
  function show(i){
    const o=document.createElement('div');o.className='show';document.body.append(o);let k=i;
    const draw=()=>{o.innerHTML='';const u=Math.min(innerWidth/28,innerHeight/15.75);const el=slideEl(S()[k],u,false,thm(),LAY);el.style.margin='auto';o.append(el)};
    const key=e=>{if(e.key==='Escape')end();else if(['ArrowRight','ArrowDown',' ','PageDown','Enter'].includes(e.key)){e.preventDefault();if(k<S().length-1){k++;draw()}else end()}else if(['ArrowLeft','ArrowUp','PageUp','Backspace'].includes(e.key)){e.preventDefault();if(k>0){k--;draw()}}};
    const end=()=>{removeEventListener('keydown',key,true);removeEventListener('resize',draw);if(document.fullscreenElement)document.exitFullscreen().catch(()=>{});o.remove()};
    addEventListener('keydown',key,true);addEventListener('resize',draw);o.onclick=()=>{if(k<S().length-1){k++;draw()}else end()};
    draw();o.requestFullscreen?.().catch(()=>{});document.addEventListener('fullscreenchange',function f(){if(!document.fullscreenElement){document.removeEventListener('fullscreenchange',f);if(o.isConnected)end()}})}
  cleanup=()=>{removeEventListener('resize',rs);cleanup=()=>{}};
  sync=()=>{};all()}

list();
})();
