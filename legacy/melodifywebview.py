import threading
import json
import os
import sys
import time
import shutil
import subprocess
import webbrowser
from pathlib import Path
from datetime import datetime, timedelta
import re

# ── optional deps ──────────────────────────────────────────────────────────────
try:
    from PIL import Image
    PIL_AVAILABLE = True
except ImportError:
    PIL_AVAILABLE = False

try:
    import requests
    REQUESTS_AVAILABLE = True
except ImportError:
    REQUESTS_AVAILABLE = False

try:
    import yt_dlp
    YTDLP_AVAILABLE = True
except ImportError:
    YTDLP_AVAILABLE = False

try:
    from pytubefix import Search
    PYTUBE_AVAILABLE = True
except ImportError:
    PYTUBE_AVAILABLE = False

try:
    from pypresence import Presence
    PYPRESENCE_AVAILABLE = True
except ImportError:
    PYPRESENCE_AVAILABLE = False


def lrclib_fetch(title: str, artist: str) -> dict:
    """
    Fetch lyrics from lrclib.net — free, no auth.
    Returns dict with keys:
      'plain'  – plain text lyrics (str or None)
      'synced' – list of (seconds_float, line_str) tuples, or []
    """
    result = {"plain": None, "synced": []}
    if not REQUESTS_AVAILABLE:
        return result
    try:
        import urllib.parse
        params = urllib.parse.urlencode({"track_name": title, "artist_name": artist})
        r = requests.get(
            f"https://lrclib.net/api/get?{params}", timeout=8,
            headers={"User-Agent": "Melodify/1.0"})
        if r.status_code != 200:
            # try without artist
            params2 = urllib.parse.urlencode({"track_name": title})
            r = requests.get(
                f"https://lrclib.net/api/get?{params2}", timeout=8,
                headers={"User-Agent": "Melodify/1.0"})
        if r.status_code == 200:
            data = r.json()
            result["plain"] = (data.get("plainLyrics") or "").strip() or None
            synced_raw = data.get("syncedLyrics") or ""
            if synced_raw:
                lines = []
                for ln in synced_raw.splitlines():
                    m = re.match(r'\[(\d+):(\d+\.\d+)\]\s*(.*)', ln)
                    if m:
                        secs = int(m.group(1)) * 60 + float(m.group(2))
                        lines.append((secs, m.group(3)))
                result["synced"] = lines
    except Exception as e:
        print(f"lrclib error: {e}")
    return result


try:
    import pygame
    pygame.mixer.pre_init(44100, -16, 2, 2048)
    pygame.mixer.init()
    PYGAME_AVAILABLE = True
except Exception:
    PYGAME_AVAILABLE = False

def _check_ffmpeg():
    candidates = [["ffmpeg", "-version"]]
    if sys.platform.startswith("win"):
        scoop_ffmpeg = Path.home() / "scoop" / "shims" / "ffmpeg.exe"
        if scoop_ffmpeg.exists():
            candidates.append([str(scoop_ffmpeg), "-version"])
    for cmd in candidates:
        try:
            subprocess.run(cmd, capture_output=True, check=True)
            return True
        except (FileNotFoundError, subprocess.CalledProcessError):
            continue
    return False

FFMPEG_AVAILABLE = _check_ffmpeg()

DISCORD_CLIENT_ID = "1489985312204525671"
DISCORD_LARGE_IMAGE = "icon_discord_512"
DISCORD_LARGE_TEXT = "Melodify"

# ── paths ──────────────────────────────────────────────────────────────────────
def resource_path(*parts: str) -> Path:
    """Resolve bundled resources in dev and PyInstaller onefile mode."""
    if hasattr(sys, "_MEIPASS"):
        base = Path(getattr(sys, "_MEIPASS"))
    else:
        base = Path(__file__).resolve().parent
    return base.joinpath(*parts)

APP_DIR        = Path.home() / ".melodify"
MUSIC_DIR      = APP_DIR / "music"
THUMBNAILS_DIR = APP_DIR / "thumbnails"
TMP_DIR        = APP_DIR / "tmp"
DATA_FILE      = APP_DIR / "data.json"
COMPRESS_DAYS  = 30

for _d in [APP_DIR, MUSIC_DIR, THUMBNAILS_DIR, TMP_DIR]:
    _d.mkdir(parents=True, exist_ok=True)

# ── palette ────────────────────────────────────────────────────────────────────
C = {
    "bg":      "#0D0D0D",
    "bg2":     "#121212",
    "card":    "#181818",
    "hover":   "#282828",
    "sidebar": "#000000",
    "accent":  "#1DB954",
    "acc_h":   "#1ed760",
    "acc_dim": "#158a3e",
    "fg":      "#FFFFFF",
    "fg2":     "#B3B3B3",
    "dim":     "#535353",
    "prog_bg": "#404040",
    "warn":    "#F39C12",
    "liked":   "#E91E63",
}
# ── load saved accent colour (applied before DataManager so C is ready) ───────
def _load_accent():
    """Read accent colour from data.json without loading the full DataManager."""
    try:
        if DATA_FILE.exists():
            raw = json.loads(DATA_FILE.read_text(encoding="utf-8"))
            return raw.get("settings", {}).get("accent_color", None)
    except Exception:
        pass
    return None

_saved_accent = _load_accent()
if _saved_accent:
    # derive a lighter hover and darker dim variant automatically
    def _hex_scale(hex_col, factor):
        hex_col = hex_col.lstrip("#")
        r, g, b = int(hex_col[0:2],16), int(hex_col[2:4],16), int(hex_col[4:6],16)
        r = min(255, max(0, int(r * factor)))
        g = min(255, max(0, int(g * factor)))
        b = min(255, max(0, int(b * factor)))
        return f"#{r:02x}{g:02x}{b:02x}"
    C["accent"]  = _saved_accent
    C["acc_h"]   = _hex_scale(_saved_accent, 1.12)
    C["acc_dim"] = _hex_scale(_saved_accent, 0.70)


def _hex_scale(hex_col, factor):
    hex_col = hex_col.lstrip("#")
    r, g, b = int(hex_col[0:2],16), int(hex_col[2:4],16), int(hex_col[4:6],16)
    r = min(255, max(0, int(r * factor)))
    g = min(255, max(0, int(g * factor)))
    b = min(255, max(0, int(b * factor)))
    return f"#{r:02x}{g:02x}{b:02x}"

def apply_accent(color: str):
    """Update C accent colours globally. Call after changing colour."""
    C["accent"]  = color
    C["acc_h"]   = _hex_scale(color, 1.12)
    C["acc_dim"] = _hex_scale(color, 0.70)

def open_in_folder(filepath: str):
    """Open the system file manager at the folder containing filepath."""
    import platform
    folder = str(Path(filepath).parent)
    system = platform.system()
    try:
        if system == "Windows":
            subprocess.Popen(["explorer", "/select,", filepath])
        elif system == "Darwin":
            subprocess.Popen(["open", "-R", filepath])
        else:
            subprocess.Popen(["xdg-open", folder])
    except Exception as e:
        print(f"open_in_folder error: {e}")


# ══════════════════════════════════════════════════════════════════════════════
# DATA MANAGER
# ══════════════════════════════════════════════════════════════════════════════
class DataManager:
    def __init__(self):
        self.data = self._load()
        for key, default in [
            ("songs",        {}),
            ("playlists",    {}),
            ("play_history", []),
            ("settings",     {"download_dir": str(MUSIC_DIR),
                              "compress_days": COMPRESS_DAYS,
                              "accent_color":  "#1DB954"}),
        ]:
            if key not in self.data:
                self.data[key] = default
        for name in ("Default", "Liked Songs"):
            if name not in self.data["playlists"]:
                self.data["playlists"][name] = {
                    "songs": [], "created": str(datetime.now())}
        self.save()

    def _load(self):
        if DATA_FILE.exists():
            try:
                with open(DATA_FILE, "r", encoding="utf-8") as f:
                    return json.load(f)
            except Exception:
                pass
        return {}

    def save(self):
        with open(DATA_FILE, "w", encoding="utf-8") as f:
            json.dump(self.data, f, indent=2, ensure_ascii=False)

    # songs ────────────────────────────────────────────────────────────────────
    def add_song(self, sid, meta):
        self.data["songs"][sid] = meta
        if sid not in self.data["playlists"]["Default"]["songs"]:
            self.data["playlists"]["Default"]["songs"].append(sid)
        self.save()

    def get_song(self, sid):
        return self.data["songs"].get(sid)

    def update_play_time(self, sid):
        s = self.data["songs"].get(sid)
        if s:
            s["last_played"] = str(datetime.now())
            s["play_count"]  = s.get("play_count", 0) + 1
        self.data["play_history"].insert(
            0, {"id": sid, "time": str(datetime.now())})
        self.data["play_history"] = self.data["play_history"][:200]
        self.save()

    # playlists ────────────────────────────────────────────────────────────────
    def get_playlists(self):
        return self.data["playlists"]

    def create_playlist(self, name):
        if name not in self.data["playlists"]:
            self.data["playlists"][name] = {
                "songs": [], "created": str(datetime.now())}
            self.save()
            return True
        return False

    def toggle_like(self, sid):
        pl = self.data["playlists"]["Liked Songs"]["songs"]
        if sid in pl:
            pl.remove(sid)
            liked = False
        else:
            pl.append(sid)
            liked = True
        self.save()
        return liked

    def is_liked(self, sid):
        return sid in self.data["playlists"]["Liked Songs"]["songs"]

    def add_to_playlist(self, playlist, sid):
        pl = self.data["playlists"].get(playlist)
        if pl and sid not in pl["songs"]:
            pl["songs"].append(sid)
            self.save()

    def remove_from_playlist(self, playlist, sid):
        pl = self.data["playlists"].get(playlist)
        if pl and sid in pl["songs"]:
            pl["songs"].remove(sid)
            self.save()

    # compression ──────────────────────────────────────────────────────────────
    def songs_needing_compression(self):
        days = self.data["settings"].get("compress_days", COMPRESS_DAYS)
        threshold = datetime.now() - timedelta(days=days)
        out = []
        for sid, m in self.data["songs"].items():
            if m.get("compressed"):
                continue
            fp = m.get("file")
            if not fp or not Path(fp).exists():
                continue
            lp = m.get("last_played")
            da = m.get("downloaded_at")
            ref = (datetime.fromisoformat(lp) if lp
                   else datetime.fromisoformat(da) if da else None)
            if ref and ref < threshold:
                out.append(sid)
        return out

    def validate_library(self):
        """Remove or flag songs whose files no longer exist. Returns list of pruned sids."""
        pruned = []
        for sid, m in list(self.data["songs"].items()):
            fp = m.get("file")
            if not fp or not Path(fp).exists():
                pruned.append(sid)
                # remove from all playlists
                for pl in self.data["playlists"].values():
                    if sid in pl.get("songs", []):
                        pl["songs"].remove(sid)
                del self.data["songs"][sid]
        if pruned:
            self.save()
        return pruned

    def get_recommendations(self):
        counts = {}
        for m in self.data["songs"].values():
            a = m.get("artist", "")
            if a:
                counts[a] = counts.get(a, 0) + m.get("play_count", 1)
        top = sorted(counts.items(), key=lambda x: x[1], reverse=True)[:3]
        return [a for a, _ in top]


dm = DataManager()


# ══════════════════════════════════════════════════════════════════════════════
# DOWNLOADER  (yt-dlp primary, pytubefix fallback)
# ══════════════════════════════════════════════════════════════════════════════
class Downloader:
    @staticmethod
    def _fmt(sec):
        if not sec:
            return "0:00"
        m, s = divmod(int(sec), 60)
        return f"{m}:{s:02d}"

    # ── search ─────────────────────────────────────────────────────────────────
    def search(self, query, n=12):
        """Try yt-dlp first; fall back to pytubefix."""
        results = []

        # ── yt-dlp search ──
        if YTDLP_AVAILABLE:
            try:
                opts = {
                    "quiet":           True,
                    "no_warnings":     True,
                    "extract_flat":    True,
                    "default_search":  "ytsearch",
                    "noplaylist":      True,
                }
                with yt_dlp.YoutubeDL(opts) as ydl:
                    info = ydl.extract_info(
                        f"ytsearch{n}:{query} music", download=False)
                    entries = info.get("entries", []) if info else []
                    for e in entries:
                        if not e:
                            continue
                        vid = e.get("id") or e.get("url", "")
                        results.append({
                            "id":           vid,
                            "title":        e.get("title", "Unknown"),
                            "artist":       e.get("uploader") or e.get("channel", "Unknown"),
                            "duration":     self._fmt(e.get("duration")),
                            "duration_sec": e.get("duration") or 0,
                            "thumbnail":    e.get("thumbnail") or
                                            f"https://img.youtube.com/vi/{vid}/mqdefault.jpg",
                        })
                    return results
            except Exception as ex:
                print(f"yt-dlp search error: {ex}")

        # ── pytubefix fallback ──
        if PYTUBE_AVAILABLE:
            try:
                from pytubefix import Search as PTSearch
                s = PTSearch(f"{query} music")
                for v in (s.videos or [])[:n]:
                    try:
                        results.append({
                            "id":           v.video_id,
                            "title":        v.title,
                            "artist":       v.author,
                            "duration":     self._fmt(v.length),
                            "duration_sec": v.length or 0,
                            "thumbnail":    v.thumbnail_url,
                        })
                    except Exception:
                        pass
            except Exception as ex:
                print(f"pytubefix search error: {ex}")

        return results

    # ── download ───────────────────────────────────────────────────────────────
    def download(self, video_data, progress_cb=None):
        vid    = video_data["id"]
        title  = video_data["title"]
        artist = video_data["artist"]
        dur    = video_data.get("duration_sec", 0)
        thumb  = video_data.get("thumbnail")
        url    = f"https://www.youtube.com/watch?v={vid}"

        safe = re.sub(r'[<>:"/\\|?*\n\r\t]', '', title).strip()[:80] or vid
        dest = MUSIC_DIR / f"{safe}.mp3"

        if not YTDLP_AVAILABLE and not PYTUBE_AVAILABLE:
            return False, "Install yt-dlp:  pip install yt-dlp"

        # ── yt-dlp download (preferred) ────────────────────────────────────────
        if YTDLP_AVAILABLE:
            try:
                if progress_cb:
                    progress_cb(5, "Preparing…")

                def _hook(d):
                    if not progress_cb:
                        return
                    status = d.get("status")
                    if status == "downloading":
                        total     = d.get("total_bytes") or d.get("total_bytes_estimate") or 0
                        downloaded= d.get("downloaded_bytes", 0)
                        if total > 0:
                            pct = int(downloaded / total * 75) + 10
                            speed = d.get("_speed_str", "")
                            progress_cb(pct, f"Downloading… {speed}")
                        else:
                            progress_cb(40, "Downloading…")
                    elif status == "finished":
                        progress_cb(88, "Converting…")

                # Build postprocessors list conditionally
                postprocessors = [{"key": "FFmpegExtractAudio",
                                   "preferredcodec": "mp3",
                                   "preferredquality": "192"}]

                opts = {
                    "format":            "bestaudio/best",
                    "outtmpl":           str(TMP_DIR / f"{vid}.%(ext)s"),
                    "quiet":             True,
                    "no_warnings":       True,
                    "postprocessors":    postprocessors,
                    "progress_hooks":    [_hook],
                    "noplaylist":        True,
                    # if ffmpeg isn't available yt-dlp will still download raw audio
                    "ignoreerrors":      False,
                }

                with yt_dlp.YoutubeDL(opts) as ydl:
                    ydl.download([url])

                # find output file (could be .mp3 or original container)
                tmp_mp3 = TMP_DIR / f"{vid}.mp3"
                if not tmp_mp3.exists():
                    # ffmpeg wasn't available – look for any audio file
                    candidates = sorted(TMP_DIR.glob(f"{vid}.*"),
                                        key=lambda p: p.stat().st_mtime,
                                        reverse=True)
                    if not candidates:
                        return False, "Download produced no file"
                    tmp_mp3 = candidates[0]

                # move to music dir
                if dest.exists():
                    dest.unlink()
                shutil.move(str(tmp_mp3), str(dest))

                # clean up any leftover temp files for this vid
                for f in TMP_DIR.glob(f"{vid}.*"):
                    try:
                        f.unlink()
                    except Exception:
                        pass

                if progress_cb:
                    progress_cb(95, "Saving…")

            except Exception as ex:
                print(f"yt-dlp download error: {ex}")
                # fall through to pytubefix
                if not PYTUBE_AVAILABLE:
                    return False, str(ex)
            else:
                # yt-dlp succeeded – store metadata and return
                return self._finish(vid, title, artist, dur, thumb, dest, progress_cb)

        # ── pytubefix fallback download ────────────────────────────────────────
        try:
            from pytubefix import YouTube
            if progress_cb:
                progress_cb(10, "Starting download…")

            def _pt_prog(stream, chunk, remaining):
                if progress_cb and stream.filesize:
                    pct = int((1 - remaining / stream.filesize) * 65) + 10
                    progress_cb(pct, "Downloading…")

            yt     = YouTube(url, on_progress_callback=_pt_prog)
            stream = yt.streams.filter(only_audio=True).order_by("abr").last()
            if not stream:
                return False, "No audio stream found"

            tmp_file = stream.download(output_path=str(TMP_DIR),
                                       filename=f"{vid}.tmp")
            if progress_cb:
                progress_cb(80, "Converting…")
            self._ffmpeg_convert(tmp_file, str(dest))

        except Exception as ex:
            return False, str(ex)

        return self._finish(vid, title, artist, dur, thumb, dest, progress_cb)

    def _finish(self, vid, title, artist, dur, thumb, dest, progress_cb):
        """Save thumbnail + metadata after audio is on disk."""
        # thumbnail
        thumb_path = None
        if thumb and REQUESTS_AVAILABLE:
            try:
                r = requests.get(thumb, timeout=6)
                thumb_path = str(THUMBNAILS_DIR / f"{vid}.jpg")
                with open(thumb_path, "wb") as f:
                    f.write(r.content)
            except Exception:
                pass

        meta = {
            "title":        title,
            "artist":       artist,
            "file":         str(dest),
            "duration":     self._fmt(dur),
            "duration_sec": dur,
            "thumbnail":    thumb_path or thumb,
            "downloaded_at":str(datetime.now()),
            "play_count":   0,
            "last_played":  None,
            "compressed":   False,
            "video_id":     vid,
        }
        dm.add_song(vid, meta)
        if progress_cb:
            progress_cb(100, "Done!")
        return True, meta

    def _ffmpeg_convert(self, src, dst):
        try:
            subprocess.run(
                ["ffmpeg", "-y", "-i", src,
                 "-vn", "-ar", "44100", "-ac", "2", "-b:a", "192k", dst],
                check=True, capture_output=True
            )
            try:
                os.remove(src)
            except Exception:
                pass
        except (subprocess.CalledProcessError, FileNotFoundError):
            try:
                os.remove(dst)
            except Exception:
                pass
            shutil.move(src, dst)

    def compress(self, sid):
        m = dm.get_song(sid)
        if not m or not m.get("file"):
            return False
        p = Path(m["file"])
        if not p.exists():
            return False
        tmp = p.with_suffix(".cmp.mp3")
        try:
            subprocess.run(
                ["ffmpeg", "-y", "-i", str(p),
                 "-vn", "-ar", "22050", "-ac", "1", "-b:a", "64k", str(tmp)],
                check=True, capture_output=True
            )
            shutil.move(str(tmp), str(p))
            dm.data["songs"][sid]["compressed"] = True
            dm.save()
            return True
        except Exception:
            try:
                tmp.unlink()
            except Exception:
                pass
            return False


dl = Downloader()


# ══════════════════════════════════════════════════════════════════════════════
# PLAYER  (pygame – cross-platform, pause works on Windows)
# ══════════════════════════════════════════════════════════════════════════════
class Player:
    def __init__(self):
        self.current_meta = None
        self.is_playing   = False
        self.is_paused    = False
        self.start_time   = 0.0
        self.pause_offset = 0.0
        self.on_finish    = None
        self._app         = None
        self._poll_token  = 0

    def play(self, meta):
        self.stop()
        fp = meta.get("file")
        if not fp or not Path(fp).exists():
            return False
        if not PYGAME_AVAILABLE:
            return False
        try:
            pygame.mixer.music.load(fp)
            pygame.mixer.music.play()
            self.current_meta = meta
            self.is_playing   = True
            self.is_paused    = False
            self.start_time   = time.time()
            self.pause_offset = 0.0
            self._poll_token += 1
            self._poll(self._poll_token)
            return True
        except Exception as e:
            print(f"Player error: {e}")
            return False

    def toggle_pause(self):
        if not self.is_playing or not PYGAME_AVAILABLE:
            return
        if self.is_paused:
            pygame.mixer.music.unpause()
            self.start_time = time.time() - self.pause_offset
            self.is_paused  = False
            self._poll(self._poll_token)
        else:
            pygame.mixer.music.pause()
            self.pause_offset = time.time() - self.start_time
            self.is_paused    = True

    def stop(self):
        if PYGAME_AVAILABLE:
            try:
                pygame.mixer.music.stop()
            except Exception:
                pass
        self.is_playing   = False
        self.is_paused    = False
        self.current_meta = None
        self.pause_offset = 0.0
        self._poll_token += 1

    def set_volume(self, v):
        if PYGAME_AVAILABLE:
            try:
                pygame.mixer.music.set_volume(max(0.0, min(1.0, float(v))))
            except Exception:
                pass

    @property
    def position(self):
        if not self.is_playing:
            return 0
        return int(self.pause_offset if self.is_paused
                   else time.time() - self.start_time)

    def _poll(self, token):
        if token != self._poll_token:
            return
        if not self.is_playing or self.is_paused or not self._app:
            return
        if PYGAME_AVAILABLE and not pygame.mixer.music.get_busy():
            self.is_playing = False
            if self.on_finish:
                self.on_finish()
            return
        self._app.after(800, lambda t=token: self._poll(t))


player = Player()


class DiscordPresence:
    """Best-effort wrapper around Discord Rich Presence."""
    def __init__(self, client_id: str):
        self.client_id = client_id
        self._rpc = None
        self._enabled = PYPRESENCE_AVAILABLE
        self._session_start = int(time.time())

    def connect(self):
        if not self._enabled or self._rpc:
            return
        try:
            self._rpc = Presence(self.client_id)
            self._rpc.connect()
        except Exception:
            self._rpc = None

    def _send(self, **payload):
        self.connect()
        if not self._rpc:
            return
        try:
            self._rpc.update(**payload)
        except Exception:
            pass

    @staticmethod
    def _clamp_text(text, limit=128):
        return (text or "")[:limit]

    @staticmethod
    def _fmt_mmss(total_sec):
        total_sec = max(0, int(total_sec or 0))
        m, s = divmod(total_sec, 60)
        return f"{m}:{s:02d}"

    @staticmethod
    def _progress_bar(position_sec, duration_sec, width=10):
        if duration_sec <= 0:
            return None, 0
        pos = max(0, min(int(position_sec or 0), int(duration_sec)))
        frac = pos / max(1, int(duration_sec))
        filled = int(round(frac * width))
        filled = max(0, min(width, filled))
        bar = f"▰{('▰' * filled)}{('▱' * (width - filled))}▰"
        pct = int(round(frac * 100))
        return bar, pct

    @staticmethod
    def _to_unicode_bold(text):
        out = []
        for ch in text or "":
            o = ord(ch)
            if 65 <= o <= 90:      # A-Z
                out.append(chr(0x1D400 + (o - 65)))
            elif 97 <= o <= 122:   # a-z
                out.append(chr(0x1D41A + (o - 97)))
            elif 48 <= o <= 57:    # 0-9
                out.append(chr(0x1D7CE + (o - 48)))
            else:
                out.append(ch)
        return "".join(out)

    @classmethod
    def _bold_lyric_line(cls, line):
        txt = re.sub(r"\s+", " ", (line or "")).strip()
        if not txt:
            return None
        core = txt[:128]
        return f"♫ {cls._to_unicode_bold(core)}"

    def update_playing(self, meta, position_sec=0, lyric_line=None):
        title = (meta or {}).get("title", "Unknown title")[:128]
        artist = (meta or {}).get("artist", "Unknown artist")[:128]
        dur = int((meta or {}).get("duration_sec", 0) or 0)
        pos = max(0, int(position_sec or 0))
        bar, pct = self._progress_bar(pos, dur)
        lyric_txt = self._bold_lyric_line(lyric_line)

        payload = {
            "state": self._clamp_text(
                f"{title} • {bar} {pct}% ({self._fmt_mmss(pos)}/{self._fmt_mmss(dur)})"
            ) if bar else self._clamp_text(f"Listening: {title}"),
            "details": self._clamp_text(lyric_txt or f"by {artist}"),
            "large_image": DISCORD_LARGE_IMAGE,
            "large_text": DISCORD_LARGE_TEXT,
            "start": self._session_start,
        }
        self._send(**payload)

    def update_paused(self, meta, position_sec=0, lyric_line=None):
        title = (meta or {}).get("title", "Unknown title")[:128]
        artist = (meta or {}).get("artist", "Unknown artist")[:128]
        dur = int((meta or {}).get("duration_sec", 0) or 0)
        pos = max(0, int(position_sec or 0))
        bar, pct = self._progress_bar(pos, dur)
        lyric_txt = self._bold_lyric_line(lyric_line)
        payload = {
            "state": self._clamp_text(
                f"Paused: {title} • {bar} {pct}% ({self._fmt_mmss(pos)}/{self._fmt_mmss(dur)})"
            ) if bar else self._clamp_text(f"Paused: {title}"),
            "details": self._clamp_text(lyric_txt or f"by {artist}"),
            "large_image": DISCORD_LARGE_IMAGE,
            "large_text": DISCORD_LARGE_TEXT,
            "start": self._session_start,
        }
        self._send(**payload)

    def clear(self):
        if not self._rpc:
            return
        try:
            self._rpc.clear()
        except Exception:
            pass

    def close(self):
        if not self._rpc:
            return
        try:
            self._rpc.clear()
            self._rpc.close()
        except Exception:
            pass
        finally:
            self._rpc = None


discord_presence = DiscordPresence(DISCORD_CLIENT_ID)


# ══════════════════════════════════════════════════════════════════════════════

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

