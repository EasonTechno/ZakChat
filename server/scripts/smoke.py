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
expect(me['rain_id']=='smoke_alice','rain_id',me)
# friends
fr=req_json('POST','/api/v1/friends/requests',at,{'user_id':bob['user']['id']},201); rid=fr['id']
req_json('POST',f'/api/v1/friends/requests/{rid}/accept',bt,None,200)
f_list=req_json('GET','/api/v1/friends',at,None,200); expect(any(i['user']['id']==bob['user']['id'] for i in f_list['items']),'friend list',f_list)
# virtual contact
vc=req_json('POST','/api/v1/virtual-contacts',at,{'display_name':'Mochi','persona':'你是 Mochi。'},201); vid=vc['user']['id']
s,b,_=call('POST','/api/v1/friends/requests',ct,{'user_id':vid}); expect(s==200 and b['auto_accepted'],'virtual auto accept',(s,b))
s,b,_=call('POST','/api/v1/friends/requests',bt,{'user_id':vid}); expect(s==200 and b['auto_accepted'],'virtual auto accept bob',(s,b))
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
rec=req_json('DELETE',f'/api/v1/conversations/{cid}/messages/{m1["id"]}',at,None,200); expect(rec['deleted'] and rec['content'] is None,'recall',rec)
# media upload -> PUT to MinIO -> complete -> send image
up=req_json('POST','/api/v1/media/uploads',at,{'purpose':'chat_image','filename':'cat.png','mime_type':'image/png','size_bytes':11},201)
put_req=urllib.request.Request(up['upload_url'], data=b'hello-minio', headers={'Content-Type':'image/png'}, method='PUT')
with urllib.request.urlopen(put_req, timeout=15) as r:
    expect(r.status==200,'minio PUT',r.status)
comp=req_json('POST',f'/api/v1/media/uploads/{up["attachment_id"]}/complete',at,{'width':10,'height':10},200); expect(comp['status']=='ready' and comp['url'],'complete upload',comp)
img_msg=req_json('POST',f'/api/v1/conversations/{cid}/messages',at,{'client_msg_id':str(uuid.uuid4()),'content_type':'image','attachment_ids':[up['attachment_id']]},201)
url=img_msg['attachments'][0]['url']
with urllib.request.urlopen(url, timeout=15) as r:
    data=r.read(); expect(data==b'hello-minio','minio GET content',data)
print('PASS media presign PUT/GET via MinIO')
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
dis=req_json('POST',f'/api/v1/virtual-contacts/{vid}/persona/distillations',at,{'mode':'preview'},202); expect(dis['message_count']==3 and 'jasmine tea' in dis['result_persona'],'distill',dis)
applied=req_json('POST',f'/api/v1/virtual-contacts/{vid}/persona/distillations/{dis["id"]}/apply',at,{'mode':'replace'},200); expect(applied['distilled_persona']==dis['result_persona'],'apply distill',applied)
# non-owner 403 not_virtual_owner
s,b,h=call('GET',f'/api/v1/virtual-contacts/{vid}/memories',bt); expect(s==403 and b['error']['code']=='not_virtual_owner' and b['error']['request_id'] and h.get('x-request-id')==b['error']['request_id'],'not_virtual_owner',(s,b))
# trigger: bob sends to virtual (direct conv bob-virtual) -> queued then worker stub (running in server) marks skipped
bconv=req_json('POST','/api/v1/conversations',bt,{'type':'direct','peer_user_id':vid},200); bc=bconv['id']
req_json('POST',f'/api/v1/conversations/{bc}/messages',bt,{'client_msg_id':str(uuid.uuid4()),'content_type':'text','content':'hi mochi'},201)
# sync
bs=req_json('GET','/api/v1/sync/bootstrap',bt,None,200); cursor=bs['cursor']; expect(cursor>0 and bs['friends'] and bs['conversations'],'bootstrap',bs)
s,b,_=call('GET','/api/v1/sync/events?cursor=0',bt); expect(s==409 and b['error']['code']=='cursor_expired','cursor expired',(s,b))
ev=req_json('GET',f'/api/v1/sync/events?cursor=1&limit=200',bt,None,200); kinds={e['kind'] for e in ev['items']}; expect('message.new' in kinds and 'friend.accepted' in kinds and 'conversation.read' in kinds, 'sync events kinds', kinds)
# sandbox placeholders
s,b,_=call('GET',f'/api/v1/virtual-contacts/{vid}/sandbox',at); expect(s==200 and b['status']=='not_created','sandbox status',(s,b))
s,b,_=call('POST',f'/api/v1/virtual-contacts/{vid}/sandbox/start',at); expect(s==503 and b['error']['code']=='sandbox_unavailable','sandbox start 503',(s,b))
# devices / refresh / reuse
ref=req_json('POST','/api/v1/auth/refresh',None,{'refresh_token':bob['refresh_token'],'device_id':'device-smoke_bob-01'},200)
s,b,_=call('POST','/api/v1/auth/refresh',None,{'refresh_token':bob['refresh_token'],'device_id':'device-smoke_bob-01'}); expect(s==401 and b['error']['code']=='refresh_token_reused','refresh reuse',(s,b))
# group dissolve
req_json('DELETE',f'/api/v1/groups/{grp["id"]}',at,None,204)
s,b,_=call('POST',f'/api/v1/conversations/{gconv}/messages',at,{'client_msg_id':str(uuid.uuid4()),'content_type':'text','content':'x'}); expect(s==403 and b['error']['code']=='group_dissolved','group dissolved',(s,b))
# delete virtual tombstone
req_json('DELETE',f'/api/v1/virtual-contacts/{vid}',at,None,204)
s,b,_=call('POST',f'/api/v1/conversations/{bc}/messages',bt,{'client_msg_id':str(uuid.uuid4()),'content_type':'text','content':'hello?'}); expect(s==409 and b['error']['code']=='virtual_contact_deleted','virtual tombstone send',(s,b))
print('ALL PG+MINIO SMOKE CHECKS PASSED')
