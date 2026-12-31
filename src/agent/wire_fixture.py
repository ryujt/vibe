"""Transport fixture used by the Rust installed_cli_wire test. All endpoints are local."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import contextlib
import json
import os
import select
import shutil
import socket
import subprocess
import sys
import tempfile
import threading


def stream(provider, reply, background=False):
    if provider == "claude":
        events = [
            ("message_start", {"message": {"id":"msg_local","type":"message","role":"assistant","model":"test","content":[],"stop_reason":None,"usage":{"input_tokens":1,"output_tokens":0}}}),
            ("content_block_start", {"index":0,"content_block":{"type":"text","text":""}}),
            ("content_block_delta", {"index":0,"delta":{"type":"text_delta","text":reply}}),
            ("content_block_stop", {"index":0}),
            ("message_delta", {"delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":2}}),
            ("message_stop", {}),
        ]
        if reply is None:
            block = {"type":"tool_use","id":"tool_local_test","name":"Bash","input":{}}
            args = {"command":"npm test","description":"Run the local project test"}
            if background:
                args = {"command":"sh background.sh","description":"Start the fixture background task","run_in_background":True}
            events[1] = ("content_block_start", {"index":0,"content_block":block})
            events[2] = ("content_block_delta", {"index":0,"delta":{"type":"input_json_delta","partial_json":json.dumps(args)}})
            events[4][1]["delta"]["stop_reason"] = "tool_use"
    elif provider == "codex":
        message = {"type":"message","id":"msg_local","role":"assistant","content":[]}
        events = [
            ("response.created", {"response":{"id":"resp_local"}}),
            ("response.output_item.added", {"output_index":0,"item":message}),
            ("response.output_text.delta", {"item_id":"msg_local","output_index":0,"content_index":0,"delta":reply}),
            ("response.output_item.done", {"output_index":0,"item":dict(message,content=[{"type":"output_text","text":reply}])}),
            ("response.completed", {"response":{"id":"resp_local","status":"completed","output":[],"usage":{"input_tokens":1,"output_tokens":2,"total_tokens":3}}}),
        ]
    else:
        chunk = {"candidates":[{"index":0,"content":{"role":"model","parts":[{"text":reply}]},"finishReason":"STOP"}]}
        return ("data: "+json.dumps(chunk)+"\n\n").encode()
    return "".join(f"event: {typ}\ndata: {json.dumps(dict(data,type=typ))}\n\n" for typ,data in events).encode()


def has_image(provider, text):
    """The picture must reach the model itself, not only as a file path."""
    data = json.loads(text)
    if provider == "claude":
        return any(block.get("type") == "image" and block["source"]["media_type"] == "image/png"
                   for msg in data["messages"] if isinstance(msg["content"], list) for block in msg["content"])
    if provider == "codex":
        return any(block.get("type") == "input_image" and block["image_url"].startswith("data:image/png;base64,")
                   for item in data["input"] if isinstance(item.get("content"), list) for block in item["content"])
    return any(part.get("inlineData", {}).get("mimeType") == "image/png"
               for item in data["contents"] for part in item["parts"])


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        data = self.rfile.read(int(self.headers["content-length"]))
        text = data.decode()
        if self.path.split("?")[0].endswith(":countTokens"):
            self.respond(b'{"totalTokens":1}', "application/json")
            return
        if self.server.provider == "claude" and "Direct project execution fixture" in text:
            payload = json.loads(text)
            assert any(tool.get("name") == "Bash" for tool in payload["tools"])
            results = [block for msg in payload["messages"] if isinstance(msg["content"], list)
                       for block in msg["content"] if block.get("tool_use_id") == "tool_local_test"]
            background = "background completion fixture" in text
            if results:
                assert not results[-1].get("is_error")
                if not background:
                    assert "VIBE_TEST_PASSED" in str(results[-1])
            reply = "background started" if background else "npm test passed"
            self.respond(stream("claude", reply if results else None, background))
            return
        if "Direct image fixture" in text:
            assert has_image(self.server.provider, text)
            self.respond(stream(self.server.provider, "image received"))
            return
        if "Synthetic local transport marker 7824" not in text:
            self.send_error(400)
            return
        assert has_image(self.server.provider, text)
        assert "name: project-guides" in text and "name: vibe-workflow" in text
        assert "[project-guides/guides/diagram-output-guide.md]" in text
        assert all(f"`{tag}`" in text for tag in ("navigation", "state", "jobflow"))
        for tool in json.loads(text).get("tools", []):
            # Codex may namespace its single question tool. Still reject
            # every additional tool, including any inside the namespace.
            if self.server.provider == "codex" and tool.get("type") == "namespace":
                assert tool["name"] == "message_user" and len(tool["tools"]) == 1
                tool = tool["tools"][0]
            permitted = (self.server.provider == "gemini" and tool == {"functionDeclarations": []}) or (
                self.server.provider == "codex" and tool.get("type") == "function" and tool.get("name") == "request_user_input")
            assert permitted, f"unexpected tool {tool.get('name')}"
        assert "vibe_search_context" in text and "vibe_read_context" in text
        got_guide = "[project-guides/guides/navigation-diagram-guide.md]" in text
        found = "chat/1/1" in text and "TransitMarker" in text
        read = "FinalEvidence7824" in text
        self.server.observed.append((got_guide, found, read))
        if not got_guide:
            reply = '{"vibe_read_guides":["guides/navigation-diagram-guide.md"]}'
        elif not found:
            reply = '{"vibe_search_context":{"query":"TransitMarker","kind":"chat"}}'
        elif not read:
            reply = '{"vibe_read_context":["chat/1/1"]}'
        else:
            reply = "fixture reply"
        self.respond(stream(self.server.provider,reply))

    def respond(self, body, kind="text/event-stream"):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length",str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_CONNECT(self):
        target=self.server.target
        if self.path!=f"127.0.0.1:{target}":
            self.send_error(403)
            return
        with socket.create_connection(("127.0.0.1",target)) as upstream:
            self.send_response(200)
            self.end_headers()
            while True:
                ready,_,_=select.select([upstream,self.connection],[],[],15)
                if not ready: return
                for src in ready:
                    buf=src.recv(65536)
                    if not buf: return
                    (upstream if src is self.connection else self.connection).sendall(buf)


def main():
    for provider in ("claude","gemini","codex"):
        real=shutil.which(provider)
        assert real, f"{provider} is required"
        with tempfile.TemporaryDirectory() as tmp, contextlib.ExitStack() as stack:
            home=Path(tmp)
            server=stack.enter_context(ThreadingHTTPServer(("127.0.0.1",0),Fixture))
            proxy=stack.enter_context(ThreadingHTTPServer(("127.0.0.1",0),Fixture))
            server.provider=provider
            server.observed=[]
            proxy.target=server.server_port
            for service in (server,proxy):
                threading.Thread(target=service.serve_forever,daemon=True).start()
                stack.callback(service.shutdown)
            url=f"http://127.0.0.1:{server.server_port}"
            proxy_url=f"http://127.0.0.1:{proxy.server_port}"
            env=dict(HOME=tmp, PATH=os.environ["PATH"], GEMINI_CLI_HOME=tmp,CODEX_HOME=str(home/".codex"),
                     ANTHROPIC_BASE_URL=url,GOOGLE_GEMINI_BASE_URL=url,OPENAI_BASE_URL=url+"/v1",
                     ANTHROPIC_API_KEY="offline-fixture",GEMINI_API_KEY="offline-fixture",OPENAI_API_KEY="offline-fixture",
                     HTTP_PROXY=proxy_url, HTTPS_PROXY=proxy_url, ALL_PROXY=proxy_url, NO_PROXY="127.0.0.1,localhost",
                     DISABLE_TELEMETRY="1",CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",VIBE_TEST_PROVIDER=provider)
            if provider=="gemini":
                (home/".gemini").mkdir()
                (home/".gemini/settings.json").write_text('{"security":{"auth":{"selectedType":"gemini-api-key"},"folderTrust":{"enabled":false}}}')
            if provider=="codex":
                (home/".codex").mkdir()
                subprocess.run([real,"login","--with-api-key"],env=env,input=b"offline-fixture",capture_output=True,check=True)
                env.update(VIBE_REAL_CODEX=real,VIBE_FIXTURE_URL=url+"/v1")
                shim=home/"codex"
                shim.write_text("""#!/bin/sh
exec "$VIBE_REAL_CODEX" -c 'model_provider="fixture"' -c 'model="gpt-5.2"' -c 'model_providers.fixture.name="fixture"' -c "model_providers.fixture.base_url=\\"$VIBE_FIXTURE_URL\\"" -c 'model_providers.fixture.env_key="OPENAI_API_KEY"' -c 'model_providers.fixture.wire_api="responses"' "$@"
""")
                shim.chmod(0o700)
                env["PATH"]=tmp+os.pathsep+env["PATH"]
            subprocess.run([sys.argv[1],"agent::tests::isolated_cli_client","--exact","--ignored","--nocapture"],env=env,timeout=40,check=True)
            assert server.observed == [(False,False,False),(True,False,False),(True,True,False),(True,True,True)], (provider,server.observed)
            print(provider,"completed guide, search, read and final local turns",flush=True)


main()
