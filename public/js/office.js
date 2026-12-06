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
function close(){clearInterval(timer);doc=null;dirty=false;say('');ed.hidden=true;home.hidden=false;list()}
$('#exp').onclick=async()=>{
  sync();await save();const f=st.formats[doc.kind];
  dialog('Exportar «'+esc(doc.name)+'»',`<label>Formato<select id="xf">${f.map(x=>`<option value="${x}">${x.toUpperCase()}</option>`).join('')}</select></label><label><input type="checkbox" id="xs"> Guardar la copia en mi carpeta Documentos en vez de descargarla</label><p class="muted">La conversión la hace LibreOffice y puede tardar unos segundos.</p>`,async d=>{
    const fm=$('#xf',d).value;
    if($('#xs',d).checked){try{const r=await api('/api/office/docs/'+doc.id+'/save-as',{format:fm});toast('Guardado en '+r.path)}catch(x){toast(x.message,1)}}
    else location.href='/api/office/docs/'+doc.id+'/export?format='+fm},'Exportar')};
async function open(id){
  try{doc=(await api('/api/office/docs/'+id)).doc}catch(x){toast(x.message,1);return}
  home.hidden=true;ed.hidden=false;dirty=false;$('#name').value=doc.name;
  $('#fmt').innerHTML=st.formats[doc.kind].map(f=>`<option value="${f}"${f===doc.fmt?' selected':''}>.${f}</option>`).join('');
  say('');({text:textEd,sheet:sheetEd,slides:slidesEd})[doc.kind]();
  clearInterval(timer);timer=setInterval(()=>{sync();save()},AUTO)}

const tb=(h)=>{$('#tools').innerHTML=h};
const sanitize=h=>{const t=new DOMParser().parseFromString('<body>'+h,'text/html');t.querySelectorAll('script,iframe,object,embed,link,meta,style,form,svg').forEach(n=>n.remove());t.body.querySelectorAll('*').forEach(n=>{for(const a of [...n.attributes])if(/^on/i.test(a.name)||/javascript:/i.test(a.value))n.removeAttribute(a.name)});return t.body.innerHTML};

// ---------- texto ----------
function textEd(){
  tb(`<button data-c="undo" title="Deshacer">↶</button><button data-c="redo" title="Rehacer">↷</button><span class="sep"></span>
  <select id="blk" title="Estilo"><option value="p">Párrafo</option><option value="h1">Título 1</option><option value="h2">Título 2</option><option value="h3">Título 3</option><option value="blockquote">Cita</option><option value="pre">Código</option></select>
  <select id="fn" title="Fuente"><option value="">Fuente</option>${['Arial','Times New Roman','Courier New','Georgia','Verdana','Calibri','Liberation Sans','DejaVu Sans'].map(f=>`<option>${f}</option>`).join('')}</select>
  <select id="fs" title="Tamaño"><option value="">Tamaño</option>${[1,2,3,4,5,6,7].map(n=>`<option value="${n}">${[8,10,12,14,18,24,36][n-1]} pt</option>`).join('')}</select><span class="sep"></span>
  <button data-c="bold" title="Negrita"><b>N</b></button><button data-c="italic" title="Cursiva"><i>K</i></button><button data-c="underline" title="Subrayado"><u>S</u></button><button data-c="strikeThrough" title="Tachado"><s>T</s></button><button data-c="superscript" title="Superíndice">x²</button><button data-c="subscript" title="Subíndice">x₂</button>
  <input type="color" id="fc" value="#000000" title="Color del texto"><input type="color" id="bc" value="#ffff00" title="Resaltado"><span class="sep"></span>
  <button data-c="justifyLeft" title="Izquierda">⇤</button><button data-c="justifyCenter" title="Centrar">↔</button><button data-c="justifyRight" title="Derecha">⇥</button><button data-c="justifyFull" title="Justificar">≡</button><span class="sep"></span>
  <button data-c="insertUnorderedList" title="Lista">• —</button><button data-c="insertOrderedList" title="Lista numerada">1.</button><button data-c="outdent" title="Reducir sangría">◂</button><button data-c="indent" title="Aumentar sangría">▸</button><span class="sep"></span>
  <button id="lnk" title="Enlace">🔗</button><button id="img" title="Imagen">🖼</button><button id="tbl" title="Tabla">▦</button><button data-c="insertHorizontalRule" title="Línea">—</button><button data-c="removeFormat" title="Quitar formato">Tx</button><button id="fnd" title="Buscar y reemplazar">🔍</button><span class="sep"></span><span class="muted" id="wc"></span>`);
  $('#body').innerHTML='<div class="page" id="pg" contenteditable="true" spellcheck="true"></div>';
  const pg=$('#pg');pg.innerHTML=sanitize(doc.content.html||'<p><br></p>');
  const ex=(c,v)=>{pg.focus();document.execCommand(c,false,v);mark()},cnt=()=>{const t=pg.innerText.trim();$('#wc').textContent=(t?t.split(/\s+/).length:0)+' palabras'};cnt();
  sync=()=>{doc.content={html:pg.innerHTML}};pg.oninput=()=>{mark();cnt()};
  $('#tools').onclick=e=>{const b=e.target.closest('[data-c]');if(b){e.preventDefault();ex(b.dataset.c)}};
  $('#tools').onmousedown=e=>{if(e.target.closest('button'))e.preventDefault()};
  $('#blk').onchange=e=>{ex('formatBlock',e.target.value)};
  $('#fn').onchange=e=>{if(e.target.value)ex('fontName',e.target.value)};$('#fs').onchange=e=>{if(e.target.value)ex('fontSize',e.target.value)};
  $('#fc').oninput=e=>ex('foreColor',e.target.value);$('#bc').oninput=e=>ex('hiliteColor',e.target.value);
  $('#lnk').onclick=async()=>{const u=await ask('Enlace','Dirección (https://…)','https://');if(u&&/^(https?:|mailto:)/i.test(u))ex('createLink',u)};
  $('#img').onclick=()=>{const f=document.createElement('input');f.type='file';f.accept='image/png,image/jpeg,image/gif,image/webp';f.onchange=()=>{const x=f.files[0];if(!x)return;if(x.size>2097152)return toast('La imagen no puede pasar de 2 MB',1);const r=new FileReader();r.onload=()=>ex('insertImage',r.result);r.readAsDataURL(x)};f.click()};
  $('#tbl').onclick=async()=>{const v=await ask('Tabla','Filas x columnas','3x3');const m=/^(\d{1,2})\s*[x×]\s*(\d{1,2})$/i.exec(v||'');if(!m)return;ex('insertHTML','<table>'+('<tr>'+'<td><br></td>'.repeat(+m[2])+'</tr>').repeat(+m[1])+'</table><p><br></p>')};
  $('#fnd').onclick=()=>dialog('Buscar y reemplazar','<label>Buscar<input class="input" id="fa"></label><label>Reemplazar por<input class="input" id="fb"></label>',d=>{const a=$('#fa',d).value,b=$('#fb',d).value;if(!a)return;let n=0;const w=document.createTreeWalker(pg,NodeFilter.SHOW_TEXT);for(let t;t=w.nextNode();)if(t.data.includes(a)){n+=t.data.split(a).length-1;t.data=t.data.split(a).join(b)}toast(n+' reemplazos');if(n){mark();cnt()}},'Reemplazar todo');
  pg.onkeydown=e=>{if((e.ctrlKey||e.metaKey)&&e.key==='s'){e.preventDefault();sync();save(true)}};
  pg.onpaste=e=>{const h=e.clipboardData.getData('text/html');if(h){e.preventDefault();document.execCommand('insertHTML',false,sanitize(h))}}}

// ---------- hoja de cálculo ----------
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
function sheetEd(){
  const c=doc.content;c.bold=c.bold||[];let cur=[0,0];const rows=c.rows;
  tb(`<div class="fbar" style="margin:0;flex:1;min-width:260px"><b id="addr">A1</b><input class="input" id="fx" placeholder="Valor o fórmula, por ejemplo =SUM(A1:A5)"></div><span class="sep"></span>
  <button id="bd" title="Negrita"><b>N</b></button><button id="ar">+ Fila</button><button id="ac">+ Columna</button><button id="dr">− Fila</button><button id="dc">− Columna</button><span class="sep"></span>
  <button id="sa" title="Ordenar la columna A→Z">A→Z</button><button id="sd" title="Ordenar la columna Z→A">Z→A</button>
  <select id="fnc" title="Insertar función"><option value="">ƒx Función</option>${['SUM','AVERAGE','MIN','MAX','COUNT','COUNTA','PRODUCT','ROUND','ABS','SQRT','INT','MOD','POWER','IF','AND','OR','NOT','CONCAT','LEN','UPPER','LOWER','PI'].map(f=>`<option>${f}</option>`).join('')}</select>`);
  const draw=()=>{const cache=new Map(),w=Math.max(...rows.map(r=>r.length));
    $('#body').innerHTML=`<div class="gridw"><table class="sg"><thead><tr><th class="rh"></th>${Array.from({length:w},(_,i)=>`<th>${cn(i)}</th>`).join('')}</tr></thead><tbody>${rows.map((r,ri)=>`<tr><th class="rh">${ri+1}</th>${Array.from({length:w},(_,k)=>`<td class="${c.bold.includes(ri+','+k)?'b':''}"><input data-r="${ri}" data-c="${k}" value="${esc(String(calc(rows,cache,ri,k,0)))}"></td>`).join('')}</tr>`).join('')}</tbody></table></div>`;
    const sel=cur;const x=$(`input[data-r="${sel[0]}"][data-c="${sel[1]}"]`);if(x&&document.activeElement===document.body){}};
  const inp=(r,k)=>$(`input[data-r="${r}"][data-c="${k}"]`),upd=()=>{const cache=new Map();document.querySelectorAll('.sg input').forEach(x=>{if(x!==document.activeElement)x.value=String(calc(rows,cache,+x.dataset.r,+x.dataset.c,0))})};
  const setCell=(r,k,v)=>{if((rows[r][k]??'')!==v){rows[r][k]=v;mark()}};
  const body=$('#body');
  body.onfocusin=e=>{const x=e.target;if(x.dataset.r===undefined)return;cur=[+x.dataset.r,+x.dataset.c];x.value=rows[cur[0]][cur[1]]??'';$('#addr').textContent=cn(cur[1])+(cur[0]+1);$('#fx').value=x.value};
  body.oninput=e=>{const x=e.target;if(x.dataset.r!==undefined){setCell(+x.dataset.r,+x.dataset.c,x.value);$('#fx').value=x.value}};
  body.onfocusout=e=>{if(e.target.dataset.r!==undefined)setTimeout(upd,0)};
  body.onkeydown=e=>{const x=e.target;if(x.dataset.r===undefined)return;let[r,k]=[+x.dataset.r,+x.dataset.c];
    const mv={Enter:[1,0],ArrowDown:[1,0],ArrowUp:[-1,0],Tab:[0,e.shiftKey?-1:1]}[e.key];if(e.key==='Enter'&&e.shiftKey)mv[0]=-1;
    if(mv){e.preventDefault();const n=inp(Math.max(0,Math.min(rows.length-1,r+mv[0])),Math.max(0,k+mv[1]));if(n){n.focus();n.select()}}
    if((e.ctrlKey||e.metaKey)&&e.key==='s'){e.preventDefault();save(true)}};
  $('#fx').oninput=e=>{setCell(cur[0],cur[1],e.target.value);const x=inp(cur[0],cur[1]);if(x)x.value=e.target.value};
  $('#fx').onchange=()=>{draw();inp(cur[0],cur[1])?.focus()};
  const w=()=>rows[0].length;
  $('#ar').onclick=()=>{rows.splice(cur[0]+1,0,Array(w()).fill(''));c.bold=[];mark();draw()};
  $('#ac').onclick=()=>{rows.forEach(r=>r.splice(cur[1]+1,0,''));c.bold=[];mark();draw()};
  $('#dr').onclick=()=>{if(rows.length>1){rows.splice(cur[0],1);c.bold=[];mark();draw()}};
  $('#dc').onclick=()=>{if(w()>1){rows.forEach(r=>r.splice(cur[1],1));c.bold=[];mark();draw()}};
  $('#bd').onmousedown=e=>e.preventDefault();$('#bd').onclick=()=>{const k=cur[0]+','+cur[1],i=c.bold.indexOf(k);i<0?c.bold.push(k):c.bold.splice(i,1);mark();draw()};
  const srt=dir=>{const k=cur[1],cache=new Map(),v=r=>{const x=calc(rows,cache,r,k,0);return x},ix=rows.map((_,i)=>i).filter(i=>rows[i][k]!==''),o=ix.map(i=>rows[i]);
    ix.sort((a,b)=>{const x=v(a),y=v(b);return dir*(typeof x==='number'&&typeof y==='number'?x-y:String(x).localeCompare(String(y)))});
    const sorted=ix.map(i=>rows[i].slice());const pos=rows.map((_,i)=>i).filter(i=>rows[i][k]!=='');pos.forEach((p,n)=>{rows[p]=sorted[n]});c.bold=[];mark();draw()};
  $('#sa').onclick=()=>srt(1);$('#sd').onclick=()=>srt(-1);
  $('#fnc').onchange=e=>{if(!e.target.value)return;const f=e.target.value;e.target.value='';const v=(rows[cur[0]][cur[1]]||'');setCell(cur[0],cur[1],(v[0]==='='?v:'=')+f+'()');draw();const x=inp(cur[0],cur[1]);x.focus();$('#fx').value=x.value};
  sync=()=>{};draw();inp(0,0)?.focus()}

// ---------- presentaciones ----------
function slidesEd(){
  const c=doc.content;let n=0;tb(`<button id="sn">+ Diapositiva</button><button id="sc">Duplicar</button><button id="su">↑ Subir</button><button id="sdn">↓ Bajar</button><button id="sx">Eliminar</button>`);
  const S=()=>c.slides;
  const draw=()=>{$('#body').innerHTML=`<div class="slw"><div class="sll">${S().map((s,i)=>`<div class="sli${i===n?' on':''}" data-i="${i}"><small>${i+1}</small><b>${esc(s.title||'(sin título)')}</b></div>`).join('')}</div><div class="sle"><label>Título<input class="input" id="st" value="${esc(S()[n].title||'')}"></label><label>Texto (una línea por viñeta)<textarea class="input" id="sb">${esc(S()[n].body||'')}</textarea></label><div class="prev" id="pv"></div></div></div>`;pv();
    $('#st').oninput=e=>{S()[n].title=e.target.value;$('.sli.on b').textContent=e.target.value||'(sin título)';pv();mark()};$('#sb').oninput=e=>{S()[n].body=e.target.value;pv();mark()}};
  const pv=()=>{const s=S()[n];$('#pv').innerHTML=`<h3>${esc(s.title||'')}</h3>`+String(s.body||'').split('\n').filter(l=>l.trim()).map(l=>`<p>${esc(l.replace(/^\s*[-•*]\s*/,'• '))}</p>`).join('')};
  $('#body').onclick=e=>{const i=e.target.closest('[data-i]');if(i){n=+i.dataset.i;draw()}};
  $('#sn').onclick=()=>{S().splice(n+1,0,{title:'',body:''});n++;mark();draw()};
  $('#sc').onclick=()=>{S().splice(n+1,0,{...S()[n]});n++;mark();draw()};
  $('#sx').onclick=()=>{if(S().length>1){S().splice(n,1);n=Math.max(0,n-1);mark();draw()}};
  $('#su').onclick=()=>{if(n>0){[S()[n-1],S()[n]]=[S()[n],S()[n-1]];n--;mark();draw()}};
  $('#sdn').onclick=()=>{if(n<S().length-1){[S()[n+1],S()[n]]=[S()[n],S()[n+1]];n++;mark();draw()}};
  sync=()=>{};draw()}

list();
})();
