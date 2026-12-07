#!/usr/bin/env python3
"""Transform melodifywebview.py into pywebview version by excising Tk UI and injecting Api."""
import re
from pathlib import Path
import sys

ROOT = Path(__file__).parent
src = ROOT / "melodifywebview.py"
if not src.exists():
    print("Source not found")
    sys.exit(1)

content = src.read_text(encoding="utf-8")
lines = content.splitlines(keepends=True)

# Locate cut points
cut_idx = None
main_idx = None
for i, line in enumerate(lines):
    if cut_idx is None and "# PLAYLIST DROPDOWN" in line:
        cut_idx = i
    if main_idx is None and line.strip().startswith('if __name__ == "__main__":'):
        main_idx = i
        break

if cut_idx is None or main_idx is None:
    print(f"ERROR locating markers. cut={cut_idx} main={main_idx}")
    sys.exit(1)

print(f"Cutting at index {cut_idx}, main at {main_idx}")

prefix = "".join(lines[:cut_idx])

# --- Cleanups on prefix ---
# Drop GUI imports
prefix = prefix.replace("import customtkinter as ctk\n", "")
prefix = prefix.replace("import tkinter as tk\n", "")
prefix = prefix.replace("from tkinter import messagebox, filedialog\n", "")
prefix = prefix.replace("import ctypes\n", "")

# Drop ctk appearance call
prefix = re.sub(r"\s*ctk\.set_appearance_mode\([^)]+\)\s*\n", "\n", prefix)

# Drop entire Tooltip helper block (it uses tk)
prefix = re.sub(
    r"# ═+[\s\S]*?# TOOLTIP helper[\s\S]*?def _hex_scale\(hex_col, factor\):",
    "def _hex_scale(hex_col, factor):",
    prefix
)

# Remove the first duplicate _hex_scale definition that sometimes remains (the one after Tooltip removal may leave extras but harmless)

# We also keep open_in_folder, apply_accent etc as they are still used by the new API

# --- New code to inject ---
NEW_CODE = '''
# ══════════════════════════════════════════════════════════════════════════════
# PYWEBVIEW BRIDGE + LAUNCH
# ══════════════════════════════════════════════════════════════════════════════
import webview


# Patch Player for pure threading (no Tk .after)
import threading as _threading

def _wv_poll(self, token):
    if token != self._poll_token:
        return
    if not self.is_playing or self.is_paused:
        return
    if PYGAME_AVAILABLE and not pygame.mixer.music.get_busy():
        self.is_playing = False
        if getattr(self, "on_finish", None):
            self.on_finish()
        return
    t = _threading.Timer(0.8, lambda: _wv_poll(self, token))
    t.daemon = True
    t.start()

Player._poll = _wv_poll
player._app = None


class Api:
    """JS <-> Python bridge for the web UI."""
    def __init__(self):
        self.window = None
        self._dl_prog = {}  # vid -> dict
        player.on_finish = self._on_finish

    def _js(self, code):
        if self.window:
            try:
                self.window.evaluate_js(code)
            except Exception as e:
                print("evaluate_js error:", e)

    def _on_finish(self):
        discord_presence.clear()
        self._js("window.onPlayerFinish && window.onPlayerFinish()")

    # Public API
    def get_info(self):
        return {"name": "Melodify", "accent": C.get("accent", "#1DB954")}

    def search(self, q):
        q = (q or "").strip()
        if not q:
            return []
        try:
            return dl.search(q)
        except Exception as e:
            return {"error": str(e)}

    def get_library(self):
        items = []
        for sid, m in dm.data.get("songs", {}).items():
            mm = dict(m); mm["id"] = sid; mm["liked"] = dm.is_liked(sid)
            items.append(mm)
        items.sort(key=lambda x: x.get("last_played") or x.get("downloaded_at") or "", reverse=True)
        return items

    def get_playlists(self):
        return dm.get_playlists()

    def get_recs(self):
        return dm.get_recommendations()

    def play(self, sid):
        meta = dm.get_song(sid)
        if not meta:
            return {"ok": False, "error": "Song not in library"}
        if player.play(meta):
            dm.update_play_time(sid)
            discord_presence.update_playing(meta, 0)
            self._js(f"window.onNowPlaying && window.onNowPlaying({json.dumps(meta)})")
            return {"ok": True, "meta": meta}
        return {"ok": False}

    def pause(self):
        player.toggle_pause()
        m = player.current_meta
        if m:
            fn = discord_presence.update_paused if player.is_paused else discord_presence.update_playing
            fn(m, player.position)
        return self.status()

    def stop(self):
        player.stop()
        discord_presence.clear()
        self._js("window.onPlayerStop && window.onPlayerStop()")
        return {"ok": True}

    def status(self):
        m = player.current_meta
        return {
            "playing": bool(player.is_playing),
            "paused": bool(player.is_paused),
            "pos": int(player.position) if player.is_playing else 0,
            "dur": (m or {}).get("duration_sec", 0) or 0,
            "meta": m
        }

    def volume(self, v):
        try:
            player.set_volume(float(v) / 100.0)
        except Exception:
            pass
        return True

    def seek(self, sec):
        # Limited with current pygame backend; UI can re-play at offset if desired
        print(f"[webview] seek request to {sec}s (no-op in pygame player)")
        return self.status()

    def start_download(self, vdata):
        if not isinstance(vdata, dict):
            return {"ok": False, "err": "bad payload"}
        vid = vdata.get("id")
        if not vid:
            return {"ok": False, "err": "missing id"}
        self._dl_prog[vid] = {"p": 0, "s": "Starting"}

        def prog(pct, st):
            self._dl_prog[vid] = {"p": int(pct), "s": st}
            payload = json.dumps({"id": vid, "pct": int(pct), "status": st})
            self._js(f"window.onDlProgress && window.onDlProgress({payload})")

        def work():
            try:
                ok, res = dl.download(vdata, progress_cb=prog)
                if ok:
                    self._dl_prog[vid] = {"p": 100, "s": "Done"}
                    self._js(f"window.onDlDone && window.onDlDone({json.dumps(res)})")
                else:
                    self._js(f"window.onDlErr && window.onDlErr({json.dumps({'id': vid, 'err': str(res)})})")
            except Exception as ex:
                self._js(f"window.onDlErr && window.onDlErr({json.dumps({'id': vid, 'err': str(ex)})})")
        _threading.Thread(target=work, daemon=True).start()
        return {"ok": True, "vid": vid}

    def dl_progress(self, vid):
        return self._dl_prog.get(vid, {"p": 0, "s": ""})

    def lyrics(self, title, artist):
        return lrclib_fetch((title or "").strip(), (artist or "").strip())

    def like(self, sid):
        return {"liked": dm.toggle_like(sid)}

    def new_playlist(self, name):
        ok = dm.create_playlist((name or "").strip())
        return {"ok": bool(ok)}

    def add_to_playlist(self, name, sid):
        dm.add_to_playlist(name, sid)
        return {"ok": True}

    def get_song(self, sid):
        m = dm.get_song(sid)
        if m:
            mm = dict(m)
            mm["liked"] = dm.is_liked(sid)
            return mm
        return None

    def delete_song(self, sid):
        m = dm.get_song(sid)
        if m and m.get("file"):
            try:
                Path(m["file"]).unlink(missing_ok=True)
            except Exception:
                pass
        if sid in dm.data.get("songs", {}):
            del dm.data["songs"][sid]
            for p in dm.data.get("playlists", {}).values():
                if sid in p.get("songs", []):
                    p["songs"].remove(sid)
            dm.save()
        return {"ok": True}

    def compress_old(self):
        targets = dm.songs_needing_compression()
        done = 0
        for s in targets:
            if dl.compress(s):
                done += 1
        return {"done": done}

    def reveal_in_folder(self, sid):
        m = dm.get_song(sid)
        if m and m.get("file"):
            open_in_folder(m["file"])
            return {"ok": True}
        return {"ok": False}

    def get_settings(self):
        return dm.data.get("settings", {})

    def set_settings(self, patch):
        if not isinstance(patch, dict):
            return {"ok": False}
        s = dm.data.setdefault("settings", {})
        if "accent_color" in patch:
            col = str(patch["accent_color"])
            s["accent_color"] = col
            apply_accent(col)
            self._js(f'window.applyAccent && window.applyAccent("{C["accent"]}")')
        if "compress_days" in patch:
            try:
                s["compress_days"] = int(patch["compress_days"])
            except Exception:
                pass
        dm.save()
        return {"ok": True, "settings": s}

    def validate_library(self):
        pruned = dm.validate_library()
        return {"pruned": len(pruned)}


def main():
    missing = []
    for pkg, avail in [
        ("yt-dlp", YTDLP_AVAILABLE),
        ("Pillow", PIL_AVAILABLE),
        ("requests", REQUESTS_AVAILABLE),
        ("pygame", PYGAME_AVAILABLE),
        ("pypresence", PYPRESENCE_AVAILABLE),
    ]:
        if not avail:
            missing.append(pkg)
    if missing:
        print("Note: missing optional packages:", ", ".join(missing))

    api = Api()

    icon_p = resource_path("icon.ico")
    html_p = resource_path("web", "index.html")
    if not html_p.exists():
        print("FATAL: web/index.html not found next to the script or in the bundle.")
        sys.exit(1)

    win = webview.create_window(
        "Melodify",
        url=html_p.as_uri(),
        js_api=api,
        width=1280,
        height=820,
        min_size=(960, 620),
        resizable=True,
        background_color="#0D0D0D",
        text_select=False,
        icon=str(icon_p) if icon_p.exists() else None,
    )
    api.window = win

    # initial cleanup
    try:
        res = dm.validate_library()
        if res:
            print(f"Library validated, removed {len(res)} stale entries.")
    except Exception as e:
        print("validate warning:", e)

    print("Launching Melodify (pywebview + embedded UI)...")
    webview.start(debug=False)


if __name__ == "__main__":
    main()
'''

# Rebuild file: prefix + NEW_CODE + (the original main block is discarded, we provide our own)
new_content = prefix.rstrip() + "\n" + NEW_CODE + "\n"

dst = ROOT / "melodifywebview.py"
dst.write_text(new_content, encoding="utf-8")
print(f"Wrote converted file: {dst} ({len(new_content)} chars)")
print("Done.")
