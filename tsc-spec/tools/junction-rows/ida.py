import json,sys,urllib.request
URL="http://127.0.0.1:13337/mcp"
H={"Content-Type":"application/json","Accept":"application/json, text/event-stream"}
def rpc(method,params=None,id=1,sid=None):
    h=dict(H)
    if sid:h["Mcp-Session-Id"]=sid
    r=urllib.request.Request(URL,json.dumps({"jsonrpc":"2.0","id":id,"method":method,"params":params or {}}).encode(),h)
    resp=urllib.request.urlopen(r,timeout=120)
    return resp.headers.get("Mcp-Session-Id"),json.loads(resp.read())
_sid=None
def call(name,args):
    global _sid
    if not _sid:
        _sid,_=rpc("initialize",{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"c","version":"1"}})
    _,r=rpc("tools/call",{"name":name,"arguments":args},2,_sid)
    return r
if __name__=="__main__":
    global_sid,r=rpc("initialize",{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"c","version":"1"}})
    _,t=rpc("tools/list",{},2,global_sid)
    for x in t["result"]["tools"]: print(x["name"],list(x["inputSchema"].get("properties",{})))

def dec(addr, path=None):
    code=("import ida_hexrays\nc=str(ida_hexrays.decompile(%s))\nopen(%r,'w').write(c)\nlen(c)"%(addr,path or ("/tmp/claude-1000/s/874716079531/scratchpad/raw_%s.c"%hex(addr))))
    r=call("py_eval",{"code":code})
    return r["result"]["structuredContent"]["result"]
