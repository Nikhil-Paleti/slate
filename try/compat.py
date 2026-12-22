# Trial only, never merge. Old data and old apps against this build, on a throwaway database.
#   gh release download main-40c09e8 -R Nikhil-Paleti/slate -p slate-x86_64-linux-musl -O /tmp/old-server
#   gh release download cli-v0.2.0 -R Nikhil-Paleti/slate -p slate-linux-x86_64.tar.gz -O - | tar xz -C /tmp
#   chmod +x /tmp/old-server
#   python3 try/compat.py /tmp/old-server target/debug/slate /tmp/slate-linux-x86_64/slate
# Old server + data -> new server on a copy; old device sync and old CLI against the new server.
import http.server, json, os, shutil, sqlite3, subprocess, sys, threading, time, urllib.request, urllib.error
D='/tmp/slate-compat'; OLD,NEW,CLI=sys.argv[1:4]
shutil.rmtree(D,ignore_errors=True); os.makedirs(D)
SEC='a'*64; open(D+'/secret','w').write(SEC); os.chmod(D+'/secret',0o600)
def server(binary,db,port):
    p=subprocess.Popen([binary,'--db',db,'--addr',f'127.0.0.1:{port}','--proxy-secret-file',D+'/secret','--owner','me','--agent-header','X-Auth-Agent'],stdout=open(D+f'/log{port}','w'),stderr=subprocess.STDOUT)
    for _ in range(100):
        try: urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{port}/healthz',headers={'X-Slate-Proxy-Secret':SEC})); return p
        except Exception: time.sleep(.05)
    sys.exit(open(D+f'/log{port}').read())
def call(port,m,p,b=None,agent=None,ok=True):
    h={'content-type':'application/json','X-Slate-Proxy-Secret':SEC,'Remote-User':'me'}
    if agent: h['X-Auth-Agent']=agent
    r=urllib.request.Request(f'http://127.0.0.1:{port}{p}',method=m,data=None if b is None else json.dumps(b).encode(),headers=h)
    try:
        with urllib.request.urlopen(r) as f: t=f.read(); return json.loads(t) if t else None
    except urllib.error.HTTPError as e:
        t=e.read().decode()
        if ok: sys.exit(f'{m} {p} {b}: {e.code} {t}')
        return {'error':e.code,'body':t}
def dump(db):
    c=sqlite3.connect(f'file:{db}?mode=ro',uri=True); out={}
    for (t,) in c.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE '%search%' AND name NOT LIKE '%fts%' AND name NOT LIKE 'sqlite%'").fetchall():
        cols=[r[1] for r in c.execute(f'PRAGMA table_info({t})')]
        out[t]=(cols,sorted(map(repr,c.execute(f'SELECT {",".join(cols)} FROM {t}').fetchall())))
    return out
def same(a,b,skip=()):
    bad=[]
    c=0
    for t,(cols,rows) in a.items():
        if t in skip: continue
        c+=len(rows)
        if t not in b: bad.append(t+' gone'); continue
        bc,_=b[t]
        if bc!=cols:
            if bc[:len(cols)]!=cols: bad.append(f'{t} columns {cols} -> {bc}'); continue
        if len(b[t][1])!=len(rows): bad.append(f'{t} rows {len(rows)} -> {len(b[t][1])}')
        elif bc==cols and b[t][1]!=rows: bad.append(t+' rows differ')
    return c,bad
A,B=7901,7902
old=server(OLD,D+'/old.db',A)
P=lambda p,b,agent=None: call(A,'POST',p,b,agent)
P('/api/spaces',{'id':'p','name':'Personal','key':'PER'})
for i in ('gpu','print','rust'): P('/api/interests',{'id':i,'name':i,'state':'active'})
for n in range(10): P('/api/projects',{'id':f'pr{n}','space_id':'p','name':f'Topic {n}',**({'interest_id':'gpu'} if n<3 else {})})
P('/api/labels',{'id':'l','space_id':'p','name':'errand','color':'#e8813a'})
for n in range(150):
    P('/api/tasks',{'id':f't{n}','space_id':'p','title':f'Task {n}','description':'words '*(n%40),'priority':n%5,**({'project_id':f'pr{n%10}'} if n%3 else {}),**({'kind':'note'} if n%30==1 else {})},'Claude' if n%4==0 else None)
for n in range(0,150,5): call(A,'PATCH',f'/api/tasks/t{n}',{'priority':(n+1)%5,'due':'2027-01-05'},'Claude')
P('/api/habits',{'id':'h','space_id':'p','name':'Kernel','schedule':{'every':'day'}})
now=int(time.time()*1000)
P('/api/tasks/t3/time',{'started_at':now-7200000,'ended_at':now-3600000})
P('/api/tasks/t3/checklist',{'text':'one'})
P('/api/links',{'from':'t3','to':'t4','kind':'relates'})
pull0=call(A,'GET','/api/sync/pull?since=0'); cursor=pull0['cursor']
old.terminate(); old.wait()
before=dump(D+'/old.db'); shutil.copy(D+'/old.db',D+'/new.db')
v=lambda db: sqlite3.connect(db).execute('PRAGMA user_version').fetchone()[0]
print('schema before',v(D+'/new.db'))
print(subprocess.run([NEW,'--db',D+'/new.db','migrate'],capture_output=True,text=True).stdout.strip())
after=dump(D+'/new.db'); n,bad=same(before,after)
print(f'migration: {n} rows compared,', 'all kept' if not bad else bad, '| new tables:',sorted(set(after)-set(before)))
new=server(NEW,D+'/new.db',B)
# An app that synced with the old server carries on from its cursor.
r=call(B,'GET',f'/api/sync/pull?since={cursor}',ok=False)
print('old device pull from its cursor:', {k:(len(x) if isinstance(x,list) else x) for k,x in r.items()})
full=call(B,'GET','/api/sync/pull?since=0'); print('full pull:',len(full['changes']),'changes, before',len(pull0['changes']), '| change keys same:', set().union(*[c.keys() for c in full['changes']])==set().union(*[c.keys() for c in pull0['changes']]))
hlc=lambda ms,node='mac': f'{ms:016d}-00000-{node}'
push=lambda f,v,ms: call(B,'POST','/api/sync/push',{'client_id':'mac','changes':[{'entity':'task','id':'t7','field':f,'value':v,'hlc':hlc(ms)}]})['results']
call(B,'PATCH','/api/tasks/t7',{'priority':4,'due':'2027-02-01','title':'Renamed by claude'},'Claude')
print('old device push (undo priority):',push('priority',2,int(time.time()*1000)+2000), push('title','Mine',int(time.time()*1000)+2000))
L=lambda t: [(c['field'],c['agent'],c['old'],c['value'],c['settled']) for c in call(B,'GET',f'/api/tasks/{t}/agent-changes')['changes']]
print('history t7:',L('t7'))
call(B,'POST','/api/tasks',{'id':'mk','space_id':'p','title':'From claude','priority':1,'due':'2027-01-01'},'Claude'); print('history made:',L('mk'))
print('history of older changes (kept only from now):',L('t5'))
# The released command line, through a small proxy that signs it in.
class H(http.server.BaseHTTPRequestHandler):
    def go(self):
        n=int(self.headers.get('content-length') or 0); body=self.rfile.read(n) if n else None
        h={k:x for k,x in self.headers.items() if k.lower() not in('host','authorization','content-length','connection','accept-encoding')}
        h.update({'X-Slate-Proxy-Secret':SEC,'Remote-User':'me'})
        try: r=urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{B}{self.path}',method=self.command,data=body,headers=h)); c=r.status
        except urllib.error.HTTPError as e: r=e; c=e.code
        d=r.read(); self.send_response(c)
        self.send_header('content-type',r.headers.get('content-type') or 'application/json'); self.send_header('content-length',str(len(d))); self.end_headers(); self.wfile.write(d)
    do_GET=do_POST=do_PATCH=do_DELETE=do_PUT=go
    def log_message(self,*a): pass
s=http.server.ThreadingHTTPServer(('127.0.0.1',7903),H); threading.Thread(target=s.serve_forever,daemon=True).start()
env={'PATH':os.environ['PATH'],'HOME':D,'SLATE_URL':'http://127.0.0.1:7903','SLATE_TOKEN':'x','SLATE_CONFIG_DIR':D+'/cfg'}
fail=0
for a in [['use','PER'],['ls'],['show','PER-8'],['add','Pay rent !high fri'],['edit','PER-8','-p','urgent'],['done','PER-9'],['reopen','PER-9'],['check','PER-4','two'],['habits'],['interests'],['projects'],['context'],['context','--json'],['timer','start','PER-12'],['timer','stop'],['today'],['week'],['time'],['ls','--json']]:
    r=subprocess.run([CLI,*a],capture_output=True,text=True,env=env); good=r.returncode==0; fail+=not good
    print(' cli','ok  ' if good else 'FAIL',' '.join(a),'' if good else (r.stderr or r.stdout).strip()[:300])
print('cli failures',fail)
new.terminate(); new.wait()
c=sqlite3.connect(D+'/new.db'); print('integrity',c.execute('PRAGMA integrity_check').fetchone()[0],'| rows in agent_changes',c.execute('select count(*) from agent_changes').fetchone()[0])
print('errors in new server log:',sum('ERROR' in l or 'panic' in l for l in open(D+f'/log{B}')))
