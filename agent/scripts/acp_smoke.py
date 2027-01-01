#!/usr/bin/env python3
"""Minimal ACP (Agent Client Protocol) stdio smoke client for markd-agent."""
import argparse, json, os, subprocess, sys, threading, time, queue

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", default="target/debug/markd-agent")
    ap.add_argument("--home", required=True, help="GROK_HOME (data/config dir)")
    ap.add_argument("--cwd", default="/tmp/markd-agent-test")
    ap.add_argument("--prompt", default="请只回复：OK（不要调用任何工具）")
    ap.add_argument("--follow-up", action="append", default=[], help="同一 session 内追加的一轮用户消息（可重复）")
    ap.add_argument("--env", action="append", default=[], help="KEY=VALUE extra env")
    ap.add_argument("--timeout", type=int, default=120)
    ap.add_argument("--log", default="/tmp/markd-agent-stderr.log")
    args = ap.parse_args()

    os.makedirs(args.cwd, exist_ok=True)
    env = os.environ.copy()
    env["GROK_HOME"] = args.home
    env.setdefault("MARKD_AGENT_LOG", "info")
    for kv in args.env:
        k, _, v = kv.partition("=")
        env[k] = v

    logf = open(args.log, "w")
    proc = subprocess.Popen([args.binary, "--cwd", args.cwd], stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, stderr=logf, env=env, text=True, bufsize=1)
    outq = queue.Queue()

    def reader():
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                outq.put(json.loads(line))
            except Exception:
                outq.put({"_raw": line})

    threading.Thread(target=reader, daemon=True).start()
    next_id = [0]

    def send(method, params=None, is_request=True):
        msg = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            msg["params"] = params
        if is_request:
            next_id[0] += 1
            msg["id"] = next_id[0]
        proc.stdin.write(json.dumps(msg, ensure_ascii=False) + "\n")
        proc.stdin.flush()
        return msg.get("id")

    def reply(req_id, result):
        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": req_id, "result": result}, ensure_ascii=False) + "\n")
        proc.stdin.flush()

    def wait_response(req_id, deadline):
        while time.time() < deadline:
            try:
                msg = outq.get(timeout=1)
            except queue.Empty:
                if proc.poll() is not None:
                    raise SystemExit(f"agent exited early with {proc.returncode}; see {args.log}")
                continue
            handle_incoming(msg)
            if msg.get("id") == req_id and ("result" in msg or "error" in msg):
                return msg
        raise SystemExit(f"timeout waiting for response to id={req_id}; see {args.log}")

    text_chunks = []
    tool_events = []

    def handle_incoming(msg):
        if "method" in msg and "id" in msg:
            m = msg["method"]
            params = msg.get("params", {})
            if m == "session/request_permission":
                opts = params.get("options", [])
                pick = next((o for o in opts if o.get("kind") in ("allow_once", "allow_always")), opts[0] if opts else None)
                reply(msg["id"], {"outcome": {"outcome": "selected", "optionId": pick["optionId"]}} if pick else {"outcome": {"outcome": "cancelled"}})
                print(f"[permission] {params.get('toolCall',{}).get('title','')} -> allow", flush=True)
            else:
                reply(msg["id"], {})
                print(f"[agent request] {m} {json.dumps(params, ensure_ascii=False)[:200]}", flush=True)
        elif "method" in msg:
            m = msg["method"]
            p = msg.get("params", {})
            if m == "session/update":
                u = p.get("update", {})
                kind = u.get("sessionUpdate")
                if kind == "agent_message_chunk":
                    c = u.get("content", {})
                    if c.get("type") == "text":
                        text_chunks.append(c.get("text", ""))
                        print(c.get("text", ""), end="", flush=True)
                elif kind in ("tool_call", "tool_call_update"):
                    tool_events.append(u)
                    print(f"\n[{kind}] {u.get('title','')} status={u.get('status','')}", flush=True)
                elif kind in ("agent_thought_chunk",):
                    pass
                else:
                    print(f"\n[update] {kind}: {json.dumps(u, ensure_ascii=False)[:240]}", flush=True)
            elif m == "fs/read_text_file":
                reply(msg["id"], {"content": ""})
            else:
                print(f"\n[notify] {m}", flush=True)

    deadline = time.time() + args.timeout
    # initialize
    init_id = send("initialize", {
        "protocolVersion": 1,
        "clientCapabilities": {
            "fs": {"readTextFile": True, "writeTextFile": True},
            "terminal": False,
        },
        "clientInfo": {"name": "Markd", "version": "0.1"},
    })
    init = wait_response(init_id, deadline)
    if "error" in init:
        raise SystemExit(f"initialize failed: {init['error']}")
    res = init["result"]
    print(f"[init] agent={res.get('agentInfo')} authMethods={[m.get('id') for m in res.get('authMethods', [])]}", flush=True)

    # session/new
    sid = send("session/new", {"cwd": args.cwd, "mcpServers": []})
    sess = wait_response(sid, deadline)
    if "error" in sess:
        raise SystemExit(f"session/new failed: {sess['error']}")
    session_id = sess["result"]["sessionId"]
    print(f"[session] {session_id} models={sess['result'].get('models')}", flush=True)

    # session/prompt（首轮 + 可选同 session 多轮，用于验证 hosted 工具块回放）
    prompts = [args.prompt, *args.follow_up]
    ok = False
    try:
        for idx, prompt in enumerate(prompts):
            if idx > 0:
                print(f"\n=== follow-up {idx} ===", flush=True)
            pid = send("session/prompt", {"sessionId": session_id, "prompt": [{"type": "text", "text": prompt}]})
            resp = wait_response(pid, deadline)
            print(f"\n[prompt result {idx}] {json.dumps(resp, ensure_ascii=False)}", flush=True)
            if "error" in resp:
                print(f"PROMPT_ERROR: {resp['error']}", flush=True)
                print("SMOKE_RESULT=FAIL")
                raise SystemExit(2)
        print("SMOKE_RESULT=OK")
        ok = True
    finally:
        try:
            proc.terminate()
        except Exception:
            pass
        logf.close()

if __name__ == "__main__":
    main()
