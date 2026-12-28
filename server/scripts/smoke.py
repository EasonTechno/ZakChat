import json, os, urllib.request, urllib.error, uuid, sys
BASE=os.environ.get('API_BASE','http://localhost:8080')
def call(method, path, token=None, body=None, raw=False, headers=None):
    url = BASE + path
    data = None
    hdrs = dict(headers or {})
    if body is not None:
        data = json.dumps(body).encode(); hdrs['Content-Type']='application/json'
    if token: hdrs['Authorization']='Bearer '+token
    req = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    try:
        with urllib.request.urlopen(req, timeout=15) as r:
            b = r.read()
            return r.status, (json.loads(b) if b and not raw else b), dict(r.headers)
    except urllib.error.HTTPError as e:
        b = e.read()
        try: parsed = json.loads(b)
        except Exception: parsed = b.decode(errors='replace')
        return e.code, parsed, dict(e.headers)

def expect(cond, msg, extra=None):
    if not cond:
        print('FAIL:', msg, extra if extra is not None else ''); sys.exit(1)

def reg(name):
    s,b,h = call('POST','/api/v1/auth/register', body={'username':name,'password':'password123','display_name':name.title(),'device':{'device_id':f'device-{name}-01','platform':'android','name':'Smoke'}})
    expect(s==201, f'register {name}', b)
    return b

def req_json(method, path, token, body, expected):
    s,b,h = call(method, path, token, body)
    expect(s==expected, f'{method} {path} -> {expected}', (s,b))
    return b

alice=reg('smoke_alice'); bob=reg('smoke_bob'); carol=reg('smoke_carol')
at=alice['access_token']; bt=bob['access_token']; ct=carol['access_token']
me=req_json('GET','/api/v1/me',at,None,200); expect(me['username'] if 'username' in me else True,'me',me)
expect(me['zak_id']=='smoke_alice','zak_id',me)
# friends
fr=req_json('POST','/api/v1/friends/requests',at,{'user_id':bob['user']['id']},201); rid=fr['id']
req_json('POST',f'/api/v1/friends/requests/{rid}/accept',bt,None,200)
f_list=req_json('GET','/api/v1/friends',at,None,200); expect(any(i['user']['id']==bob['user']['id'] for i in f_list['items']),'friend list',f_list)
# virtual contact
vc=req_json('POST','/api/v1/virtual-contacts',at,{'display_name':'Mochi','persona':'你是 Mochi。'},201); vid=vc['user']['id']
s,b,_=call('POST','/api/v1/friends/requests',ct,{'user_id':vid}); expect(s==201 and b['status']=='pending' and not b['auto_accepted'],'virtual request pending',(s,b))
req_json('POST',f'/api/v1/virtual-contacts/{vid}/friend-requests/{b["id"]}/accept',at,None,200)
s,b,_=call('POST','/api/v1/friends/requests',bt,{'user_id':vid}); expect(s==201 and b['status']=='pending' and not b['auto_accepted'],'virtual request pending bob',(s,b))
req_json('POST',f'/api/v1/virtual-contacts/{vid}/friend-requests/{b["id"]}/accept',at,None,200)
pov=req_json('GET',f'/api/v1/virtual-contacts/{vid}/pov/friends',at,None,200); expect(any(i['user']['id']==bob['user']['id'] for i in pov['items']),'pov friends',pov)
pov_conv=req_json('GET',f'/api/v1/virtual-contacts/{vid}/pov/conversations',at,None,200); expect(isinstance(pov_conv['items'],list),'pov conversations',pov_conv)
# direct conversation alice-bob & bob-virtual
conv=req_json('POST','/api/v1/conversations',at,{'type':'direct','peer_user_id':bob['user']['id']},201); cid=conv['id']
s,b,_=call('POST','/api/v1/conversations',at,{'type':'direct','peer_user_id':bob['user']['id']}); expect(s==200 and b['id']==cid,'conv idempotent',(s,b))
# messages
cid_key=str(uuid.uuid4())
m1=req_json('POST',f'/api/v1/conversations/{cid}/messages',at,{'client_msg_id':cid_key,'content_type':'text','content':'hello pg'},201)
s,b,_=call('POST',f'/api/v1/conversations/{cid}/messages',at,{'client_msg_id':cid_key,'content_type':'text','content':'hello pg'}); expect(s==200 and b['id']==m1['id'],'msg idempotent',(s,b))
for i in range(2,5):
    req_json('POST',f'/api/v1/conversations/{cid}/messages',at if i%2 else bt,{'client_msg_id':str(uuid.uuid4()),'content_type':'text','content':f'msg {i}'},201)
hist=req_json('GET',f'/api/v1/conversations/{cid}/messages?limit=2',bt,None,200); expect(len(hist['items'])==2 and hist['items'][0]['seq']==4 and hist['has_more'],'pagination',hist)
hist2=req_json('GET',f'/api/v1/conversations/{cid}/messages?limit=2&before_seq={hist["next_before_seq"]}',bt,None,200); expect(hist2['items'][0]['seq']==2,'pagination page2',hist2)
rd=req_json('POST',f'/api/v1/conversations/{cid}/read',bt,{'seq':4},200); expect(any(m['user_id']==bob['user']['id'] and m['last_read_seq']==4 for m in rd['members']),'read state',rd)
# recall
rec=req_json('DELETE',f'/api/v1/conversations/{cid}/messages/{m1["id"]}',at,None,200); expect(rec['deleted'] and rec['content'] is None and rec.get('delete_kind')=='recall' and rec.get('deleted_by')==alice['user']['id'],'recall',rec)
# delete (new, any time; sender only)
m5=req_json('POST',f'/api/v1/conversations/{cid}/messages',at,{'client_msg_id':str(uuid.uuid4()),'content_type':'text','content':'to delete'},201)
s,b,_=call('POST',f'/api/v1/conversations/{cid}/messages/{m5["id"]}/delete',bt); expect(s==403,'peer cannot delete',(s,b))
m5d=req_json('POST',f'/api/v1/conversations/{cid}/messages/{m5["id"]}/delete',at,None,200); expect(m5d['deleted'] and m5d['content'] is None and m5d.get('delete_kind')=='delete' and m5d.get('deleted_by')==alice['user']['id'],'delete',m5d)
m5d2=req_json('POST',f'/api/v1/conversations/{cid}/messages/{m5["id"]}/delete',at,None,200); expect(m5d2['deleted_at']==m5d['deleted_at'],'delete idempotent',m5d2)
# media upload -> PUT to MinIO -> complete -> send image
up=req_json('POST','/api/v1/media/uploads',at,{'purpose':'chat_image','filename':'cat.png','mime_type':'image/png','size_bytes':11},201)
put_req=urllib.request.Request(up['upload_url'], data=b'hello-minio', headers={'Content-Type':'image/png'}, method='PUT')
with urllib.request.urlopen(put_req, timeout=15) as r:
    expect(r.status==200,'minio PUT',r.status)
comp=req_json('POST',f'/api/v1/media/uploads/{up["attachment_id"]}/complete',at,{'width':10,'height':10},200); expect(comp['status']=='ready' and comp['url'],'complete upload',comp)
img_msg=req_json('POST',f'/api/v1/conversations/{cid}/messages',at,{'client_msg_id':str(uuid.uuid4()),'content_type':'image','attachment_ids':[up['attachment_id']]},201)
url=img_msg['attachments'][0]['url']
expect(url.startswith(BASE+'/api/v1/media/') and '/content?token=' in url,'stable content url',url)
for _ in range(2):
    with urllib.request.urlopen(url, timeout=15) as r:
        data=r.read(); expect(data==b'hello-minio','minio GET content',data)
# anonymous without token denied
try:
    urllib.request.urlopen(BASE+f'/api/v1/media/{up["attachment_id"]}/content', timeout=15)
    expect(False,'anonymous content must be denied')
except urllib.error.HTTPError as e:
    expect(e.code==401,'anonymous content 401',e.code)
print('PASS media presign PUT + stable content proxy via MinIO')
# moments
mi=req_json('POST','/api/v1/media/uploads',at,{'purpose':'moment_image','filename':'m.png','mime_type':'image/png','size_bytes':5},201); req_json('POST',f'/api/v1/media/uploads/{mi["attachment_id"]}/complete',at,{},200)
mo=req_json('POST','/api/v1/moments',at,{'content':'pg moment','visibility':'friends','media':[{'attachment_id':mi['attachment_id'],'width':5,'height':5}]},201)
feed=req_json('GET','/api/v1/moments/feed',bt,None,200); expect(any(m['id']==mo['id'] for m in feed['items']),'moment feed',feed)
req_json('PUT',f'/api/v1/moments/{mo["id"]}/like',bt,{},200)
c=req_json('POST',f'/api/v1/moments/{mo["id"]}/comments',bt,{'content':'nice'},201); expect(c['content']=='nice','comment',c)
# group + impersonation + memories + distill
grp=req_json('POST','/api/v1/groups',at,{'name':'Smoke Group','member_ids':[bob['user']['id'],vid]},201); gconv=grp['conversation_id']
imp=req_json('POST',f'/api/v1/virtual-contacts/{vid}/impersonate',at,{'client_msg_id':str(uuid.uuid4()),'conversation_id':gconv,'content_type':'text','content':'I love jasmine tea'},201)
expect(imp['source']=='impersonation' and imp['sender_id']==vid and imp['actor_id']==alice['user']['id'],'impersonation',imp)
req_json('POST',f'/api/v1/virtual-contacts/{vid}/memories',at,{'content':'Born in spring','importance':4},201)
mem=req_json('GET',f'/api/v1/virtual-contacts/{vid}/memories',at,None,200); expect(len(mem['items'])==1,'memories',mem)
s,b,_=call('POST',f'/api/v1/virtual-contacts/{vid}/persona/distillations',at,{'mode':'preview'}); expect(s==422 and b['error']['details']['reason']=='insufficient_impersonation_samples','distill insufficient',(s,b))
for txt in ['hello from owner','speaks quietly']:
    req_json('POST',f'/api/v1/virtual-contacts/{vid}/impersonate',at,{'client_msg_id':str(uuid.uuid4()),'conversation_id':gconv,'content_type':'text','content':txt},201)
import time
s,dis,_=call('POST',f'/api/v1/virtual-contacts/{vid}/persona/distillations',at,{'mode':'preview'}); expect(s==202 and dis['status']=='pending','distill queued pending',(s,dis))
for _ in range(40):
    s,dis,_=call('GET',f'/api/v1/virtual-contacts/{vid}/persona/distillations/{dis["id"]}',at)
    if s==200 and dis.get('status') in ('succeeded','failed'): break
    time.sleep(0.25)
# No BYOK key configured yet -> LLM distillation must fail explicitly (no fake persona).
expect(s==200 and dis['status']=='failed' and dis['message_count']==3 and dis.get('error_code')=='ai_not_configured' and dis.get('result_persona') is None,'async distill fails without ai key',(s,dis))
s,b,_=call('POST',f'/api/v1/virtual-contacts/{vid}/persona/distillations/{dis["id"]}/apply',at,{'mode':'replace'}); expect(s==409 and b['error']['code']=='distillation_not_ready','apply failed distill rejected',(s,b))
# BYOK unified AI config smoke (no real paid model call).
s,cfg,_=call('GET','/api/v1/me/ai-config',at); expect(s==200 and cfg['configured']==False and cfg['has_key']==False,'ai config empty',(s,cfg))
s,sug,_=call('POST','/api/v1/ai/suggestions',at,{}); expect(s==200 and sug['status']=='ai_not_configured' and sug['degraded'] and sug['items']==[],'suggestions no key',(s,sug))
s,c,_=call('PUT','/api/v1/me/ai-config',at,{'provider':'custom','base_url':'http://127.0.0.1:9/v1','model':'smoke-model','api_key':'sk-smoke-secret-abcd1234'}); expect(s==200 and c['has_key'] and c['api_key_last4']=='1234' and 'sk-smoke-secret' not in json.dumps(c) and 'api_key_encrypted' not in json.dumps(c),'ai config save masked',(s,c))
s,c2,_=call('GET','/api/v1/me/ai-config',at); expect(s==200 and c2['configured'] and c2['api_key_last4']=='1234' and 'sk-smoke-secret' not in json.dumps(c2),'ai config get masked',(s,c2))
s,t,_=call('POST','/api/v1/me/ai-config/test',at); expect(s==200 and t.get('ok')==False and t.get('code') and 'sk-smoke-secret' not in json.dumps(t),'ai config test friendly failure',(s,t))
s,sug,_=call('POST','/api/v1/ai/suggestions',at,{'refresh':True}); expect(s==200 and sug['status']=='ai_error' and sug['degraded'] and sug['items']==[],'suggestions degraded on provider failure',(s,sug))
s,_,_=call('DELETE','/api/v1/me/ai-config',at); expect(s==204,'ai config delete',s)
s,sug,_=call('POST','/api/v1/ai/suggestions',at,{}); expect(s==200 and sug['status']=='ai_not_configured','suggestions no key after delete',(s,sug))
print('PASS BYOK config/test/suggestions smoke')
# non-owner 403 not_virtual_owner
s,b,h=call('GET',f'/api/v1/virtual-contacts/{vid}/memories',bt); expect(s==403 and b['error']['code']=='not_virtual_owner' and b['error']['request_id'] and h.get('x-request-id')==b['error']['request_id'],'not_virtual_owner',(s,b))
# trigger: bob sends to virtual (direct conv bob-virtual) -> queued then worker stub (running in server) marks skipped
bconv=req_json('POST','/api/v1/conversations',bt,{'type':'direct','peer_user_id':vid},200); bc=bconv['id']
req_json('POST',f'/api/v1/conversations/{bc}/messages',bt,{'client_msg_id':str(uuid.uuid4()),'content_type':'text','content':'hi mochi'},201)
# sync
bs=req_json('GET','/api/v1/sync/bootstrap',bt,None,200); cursor=bs['cursor']; expect(cursor>0 and bs['friends'] and bs['conversations'],'bootstrap',bs)
s,b,_=call('GET','/api/v1/sync/events?cursor=0',bt); expect(s==409 and b['error']['code']=='cursor_expired','cursor expired',(s,b))
ev=req_json('GET',f'/api/v1/sync/events?cursor=1&limit=200',bt,None,200); kinds={e['kind'] for e in ev['items']}; expect('message.new' in kinds and 'friend.accepted' in kinds and 'conversation.read' in kinds, 'sync events kinds', kinds)
# sandbox lifecycle: real Docker orchestrator when SANDBOX_RUNNER=docker,
# otherwise the explicit 503 sandbox_unavailable placeholder
s,b,_=call('GET',f'/api/v1/virtual-contacts/{vid}/sandbox',at); expect(s==200 and b['status']=='not_created','sandbox status',(s,b))
s,b,_=call('POST',f'/api/v1/virtual-contacts/{vid}/sandbox/start',at)
sandbox_docker = s==200
expect((s==200 and b['status']=='running') or (s==503 and b['error']['code']=='sandbox_unavailable'),'sandbox start',(s,b))
if sandbox_docker:
    container = b['container_name']
    session = b['session_id']
    print('PASS sandbox start', container)
    s,ex,_=call('POST',f'/api/v1/virtual-contacts/{vid}/sandbox/exec',at,{'command':'id && pwd','timeout_ms':10000})
    expect(s==200 and ex['exit_code']==0 and 'uid=10001' in ex['stdout'] and '/workspace' in ex['stdout'],'sandbox exec non-root workspace',(s,ex))
    s,ro,_=call('POST',f'/api/v1/virtual-contacts/{vid}/sandbox/exec',at,{'command':'touch /etc/zakchat_should_fail','timeout_ms':10000})
    expect(s==200 and ro['exit_code']!=0,'sandbox read-only rootfs',(s,ro))
    s,wk,_=call('POST',f'/api/v1/virtual-contacts/{vid}/sandbox/exec',at,{'command':'echo smoke > /workspace/smoke.txt && cat /workspace/smoke.txt','timeout_ms':10000})
    expect(s==200 and wk['exit_code']==0 and wk['stdout'].strip()=='smoke','sandbox writable workspace',(s,wk))
    s,lg,_=call('GET',f'/api/v1/virtual-contacts/{vid}/sandbox/logs?stream=exec',at)
    expect(s==200 and len(lg['items'])>0,'sandbox exec logs',(s,lg))
    s,rs,_=call('POST',f'/api/v1/virtual-contacts/{vid}/sandbox/restart',at)
    expect(s==200 and rs['status']=='running' and rs['session_id']!=session,'sandbox restart',(s,rs))
    s,st,_=call('POST',f'/api/v1/virtual-contacts/{vid}/sandbox/stop',at)
    expect(s==200 and st['status']=='stopped' and st['stop_reason']=='manual','sandbox stop',(s,st))
    print('PASS sandbox exec/logs/restart/stop')
# devices / refresh / reuse
ref=req_json('POST','/api/v1/auth/refresh',None,{'refresh_token':bob['refresh_token'],'device_id':'device-smoke_bob-01'},200)
s,b,_=call('POST','/api/v1/auth/refresh',None,{'refresh_token':bob['refresh_token'],'device_id':'device-smoke_bob-01'}); expect(s==401 and b['error']['code']=='refresh_token_reused','refresh reuse',(s,b))
# group dissolve
req_json('DELETE',f'/api/v1/groups/{grp["id"]}',at,None,204)
s,b,_=call('POST',f'/api/v1/conversations/{gconv}/messages',at,{'client_msg_id':str(uuid.uuid4()),'content_type':'text','content':'x'}); expect(s==403 and b['error']['code']=='group_dissolved','group dissolved',(s,b))
# delete virtual tombstone (removes sandbox container + workspace volume)
req_json('DELETE',f'/api/v1/virtual-contacts/{vid}',at,None,204)
if sandbox_docker:
    s,b,_=call('GET',f'/api/v1/virtual-contacts/{vid}/sandbox',at); expect(s==200 and b['status']=='removed','sandbox removed on delete',(s,b))
s,b,_=call('POST',f'/api/v1/conversations/{bc}/messages',bt,{'client_msg_id':str(uuid.uuid4()),'content_type':'text','content':'hello?'}); expect(s==409 and b['error']['code']=='virtual_contact_deleted','virtual tombstone send',(s,b))
print('ALL PG+MINIO SMOKE CHECKS PASSED')
