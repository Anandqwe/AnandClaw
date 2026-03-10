/// Web UI assets — embedded in the binary as static strings.
pub fn index_html() -> &'static str {
    r##"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>AnandClaw</title>
    <link rel="stylesheet" href="/style.css">
</head>
<body>
    <nav id="nav">
        <div class="nav-brand">AnandClaw</div>
        <div class="nav-links">
            <a href="#" class="nav-link active" data-view="chat">Chat</a>
            <a href="#" class="nav-link" data-view="dashboard">Dashboard</a>
        </div>
        <div class="nav-status">
            <span id="ws-status" class="status-dot disconnected"></span>
        </div>
    </nav>
    <main id="app">
        <!-- Chat View -->
        <div id="view-chat" class="view active">
            <div id="messages" class="messages"></div>
            <form id="chat-form" class="chat-input">
                <input type="text" id="chat-input" placeholder="Type a message..." autocomplete="off">
                <button type="submit">Send</button>
            </form>
        </div>
        <!-- Dashboard View -->
        <div id="view-dashboard" class="view">
            <div class="dashboard-grid">
                <div class="card">
                    <h3>Status</h3>
                    <div id="dash-status">Connecting...</div>
                </div>
                <div class="card">
                    <h3>Uptime</h3>
                    <div id="dash-uptime">--</div>
                </div>
                <div class="card">
                    <h3>WebSocket Clients</h3>
                    <div id="dash-ws">0</div>
                </div>
                <div class="card">
                    <h3>Version</h3>
                    <div id="dash-version">--</div>
                </div>
            </div>
            <div class="card log-card">
                <h3>Events</h3>
                <div id="dash-events" class="events-log"></div>
            </div>
        </div>
    </main>
    <script src="/chat.js"></script>
    <script src="/dashboard.js"></script>
</body>
</html>"##
}

pub fn style_css() -> &'static str {
    r##"*,*::before,*::after{box-sizing:border-box;margin:0;padding:0}
:root{--bg:#0d1117;--bg2:#161b22;--bg3:#21262d;--fg:#c9d1d9;--fg2:#8b949e;
--accent:#58a6ff;--green:#3fb950;--red:#f85149;--border:#30363d;--radius:8px}
body{font-family:system-ui,-apple-system,sans-serif;background:var(--bg);color:var(--fg);
height:100vh;display:flex;flex-direction:column;overflow:hidden}
#nav{display:flex;align-items:center;padding:0 1rem;height:48px;background:var(--bg2);
border-bottom:1px solid var(--border);gap:1rem}
.nav-brand{font-weight:700;font-size:1.1rem;color:var(--accent)}
.nav-links{display:flex;gap:.5rem}
.nav-link{color:var(--fg2);text-decoration:none;padding:.3rem .7rem;border-radius:var(--radius);
font-size:.9rem;transition:all .15s}
.nav-link:hover,.nav-link.active{color:var(--fg);background:var(--bg3)}
.nav-status{margin-left:auto}
.status-dot{display:inline-block;width:10px;height:10px;border-radius:50%}
.status-dot.connected{background:var(--green)}
.status-dot.disconnected{background:var(--red)}
#app{flex:1;overflow:hidden}
.view{display:none;height:100%}.view.active{display:flex;flex-direction:column}
/* Chat */
.messages{flex:1;overflow-y:auto;padding:1rem;display:flex;flex-direction:column;gap:.5rem}
.msg{padding:.6rem 1rem;border-radius:var(--radius);max-width:80%;word-break:break-word;
line-height:1.5;font-size:.95rem}
.msg.user{align-self:flex-end;background:var(--accent);color:#fff}
.msg.assistant{align-self:flex-start;background:var(--bg2);border:1px solid var(--border)}
.msg.system{align-self:center;color:var(--fg2);font-size:.85rem;font-style:italic}
.chat-input{display:flex;padding:.75rem 1rem;gap:.5rem;border-top:1px solid var(--border);
background:var(--bg2)}
.chat-input input{flex:1;background:var(--bg3);border:1px solid var(--border);color:var(--fg);
padding:.5rem .75rem;border-radius:var(--radius);font-size:.95rem;outline:none}
.chat-input input:focus{border-color:var(--accent)}
.chat-input button{background:var(--accent);color:#fff;border:none;padding:.5rem 1.2rem;
border-radius:var(--radius);cursor:pointer;font-size:.95rem;font-weight:600}
.chat-input button:hover{opacity:.9}
/* Dashboard */
.dashboard-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));
gap:1rem;padding:1rem}
.card{background:var(--bg2);border:1px solid var(--border);border-radius:var(--radius);
padding:1rem}
.card h3{font-size:.85rem;color:var(--fg2);margin-bottom:.5rem;text-transform:uppercase;
letter-spacing:.05em}
.card div{font-size:1.3rem;font-weight:600}
.log-card{margin:0 1rem 1rem;flex:1;display:flex;flex-direction:column;overflow:hidden}
.log-card div{font-size:.85rem;font-weight:400}
.events-log{flex:1;overflow-y:auto;font-family:monospace;font-size:.8rem;color:var(--fg2);
padding:.5rem;background:var(--bg);border-radius:4px;max-height:300px}
.events-log .event{padding:2px 0;border-bottom:1px solid var(--border)}
@media(max-width:600px){.msg{max-width:95%}.dashboard-grid{grid-template-columns:1fr}}"##
}

pub fn chat_js() -> &'static str {
    r##"(function(){
  const WS_URL=(location.protocol==='https:'?'wss://':'ws://')+location.host+'/ws';
  let ws=null,reconnectTimer=null;
  const msgs=document.getElementById('messages');
  const form=document.getElementById('chat-form');
  const input=document.getElementById('chat-input');
  const dot=document.getElementById('ws-status');

  function connect(){
    ws=new WebSocket(WS_URL);
    ws.onopen=()=>{
      dot.className='status-dot connected';
      addMsg('system','Connected to gateway');
      if(reconnectTimer){clearTimeout(reconnectTimer);reconnectTimer=null;}
    };
    ws.onclose=()=>{
      dot.className='status-dot disconnected';
      addMsg('system','Disconnected. Reconnecting...');
      reconnectTimer=setTimeout(connect,3000);
    };
    ws.onerror=()=>{ws.close();};
    ws.onmessage=(e)=>{
      try{
        const data=JSON.parse(e.data);
        if(data.type==='chat_message'){
          addMsg(data.role||'assistant',data.content);
        }else if(data.type==='connected'){
          // Welcome message handled by onopen
        }else if(data.type==='ping'){
          // Heartbeat, ignore
        }
      }catch(err){}
    };
  }

  function addMsg(role,text){
    const el=document.createElement('div');
    el.className='msg '+role;
    el.textContent=text;
    msgs.appendChild(el);
    msgs.scrollTop=msgs.scrollHeight;
  }

  form.addEventListener('submit',(e)=>{
    e.preventDefault();
    const text=input.value.trim();
    if(!text)return;
    addMsg('user',text);
    if(ws&&ws.readyState===WebSocket.OPEN){
      ws.send(JSON.stringify({type:'chat',content:text}));
    }
    input.value='';
  });

  // View switching
  document.querySelectorAll('.nav-link').forEach(link=>{
    link.addEventListener('click',(e)=>{
      e.preventDefault();
      document.querySelectorAll('.nav-link').forEach(l=>l.classList.remove('active'));
      link.classList.add('active');
      const view=link.dataset.view;
      document.querySelectorAll('.view').forEach(v=>v.classList.remove('active'));
      document.getElementById('view-'+view).classList.add('active');
    });
  });

  connect();
})();"##
}

pub fn dashboard_js() -> &'static str {
    r##"(function(){
  const statusEl=document.getElementById('dash-status');
  const uptimeEl=document.getElementById('dash-uptime');
  const wsEl=document.getElementById('dash-ws');
  const versionEl=document.getElementById('dash-version');
  const eventsEl=document.getElementById('dash-events');

  async function refresh(){
    try{
      const r=await fetch('/api/v1/status');
      const d=await r.json();
      statusEl.textContent=d.status||'unknown';
      uptimeEl.textContent=formatUptime(d.uptime_secs||0);
      wsEl.textContent=String(d.ws_connections||0);
      versionEl.textContent=d.version||'--';
    }catch(e){
      statusEl.textContent='Error';
    }
  }

  function formatUptime(secs){
    const h=Math.floor(secs/3600);
    const m=Math.floor((secs%3600)/60);
    const s=secs%60;
    if(h>0)return h+'h '+m+'m';
    if(m>0)return m+'m '+s+'s';
    return s+'s';
  }

  function addEvent(text){
    const el=document.createElement('div');
    el.className='event';
    const ts=new Date().toLocaleTimeString();
    el.textContent='['+ts+'] '+text;
    eventsEl.appendChild(el);
    if(eventsEl.children.length>200){eventsEl.removeChild(eventsEl.firstChild);}
    eventsEl.scrollTop=eventsEl.scrollHeight;
  }

  // Listen for WS events for the dashboard
  const WS_URL=(location.protocol==='https:'?'wss://':'ws://')+location.host+'/ws';
  let ws=null;
  function connectDash(){
    ws=new WebSocket(WS_URL);
    ws.onmessage=(e)=>{
      try{
        const data=JSON.parse(e.data);
        if(data.type==='status_update'){
          uptimeEl.textContent=formatUptime(data.uptime_secs||0);
          wsEl.textContent=String(data.ws_connections||0);
        }else if(data.type!=='ping'&&data.type!=='connected'){
          addEvent(data.type+': '+JSON.stringify(data).substring(0,120));
        }
      }catch(err){}
    };
    ws.onclose=()=>{setTimeout(connectDash,5000);};
    ws.onerror=()=>{ws.close();};
  }

  refresh();
  setInterval(refresh,10000);
  connectDash();
})();"##
}
