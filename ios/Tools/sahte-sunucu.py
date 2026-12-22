import json, re, struct, zlib, math, wave, os, sys, subprocess, uuid, time, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse, parse_qs

HERE = os.path.dirname(os.path.abspath(__file__))
AUDIO = os.path.join(HERE, "tone.m4a")
SECONDS = 20
if not os.path.exists(AUDIO):
    wav = os.path.join(HERE, "tone.wav")
    with wave.open(wav, "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(44100)
        frames = bytearray()
        for i in range(44100 * SECONDS):
            f = 330 if (i // 22050) % 2 == 0 else 440
            frames += struct.pack("<h", int(9000 * math.sin(2 * math.pi * f * i / 44100)))
        w.writeframes(bytes(frames))
    subprocess.run(["/usr/bin/afconvert", "-f", "m4af", "-d", "aac", wav, AUDIO], check=True)

def png(rgb, n=240):
    row = b"\x00" + bytes(rgb) * n
    raw = row * n
    def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")

TICKS = SECONDS * 10_000_000
ALBUMS = [("a1", "Gece Yolculuğu", "Ilgaz Deniz", (40, 90, 200)), ("a2", "Şehir Işıkları", "Ada Öz", (200, 80, 60)), ("a3", "İlk Kayıtlar", "Çeşitli", (60, 160, 90))]
NAMES = ["Işık", "Şarkı Bir", "Çınar", "İstasyon", "Öykü", "Ümit", "Gölge", "Yağmur", "Sabah", "Deniz", "Rüzgâr", "Akşam"]
GENRES = ["Rock", "Pop", "Rock", "", "Pop", "Rock", "Caz", "Pop", "Rock", "", "Caz", "Rock"]
ARTISTS = ["Ilgaz Deniz", "Ilgaz Deniz", "Ada Öz", "Ada Öz", "Ada Öz", "Kuzey Ay", "Kuzey Ay", "Mira Su", "Mira Su", "Ilgaz Deniz", "Efe Can", "Efe Can"]
TRACKS = []
for i, name in enumerate(NAMES):
    al = ALBUMS[i % 3]
    TRACKS.append({"Id": "t%02d" % i, "Name": name, "Type": "Audio", "Artists": [ARTISTS[i]], "AlbumArtist": al[2], "Album": al[1], "AlbumId": al[0],
                   "AlbumPrimaryImageTag": "x", "ImageTags": {}, "RunTimeTicks": TICKS, "Genres": [GENRES[i]] if GENRES[i] else []})
BYID = {t["Id"]: t for t in TRACKS}
PLAYLISTS = {"p1": {"Name": "Sabah Listesi", "items": [("e1", "t00"), ("e2", "t03"), ("e3", "t07"), ("e4", "t08")]},
             "p2": {"Name": "Yol", "items": [("e5", "t05"), ("e6", "t11")]}}
TOKEN = "mocktoken"
FETCH = {}  # sahte şarkı indirme işi (gerçeği: yükleme hizmeti, 4041 kapısı)
def fetch_status():
    """Her şarkı 6 saniyede "iner"; ikişer ikişer. Adında "hata" geçen satır başarısız olur."""
    if not FETCH: return {"job": None}
    t = time.time() - FETCH["at"]; opening = FETCH["list"] and t < 2
    rows = []
    for i, title in enumerate([] if opening else FETCH["titles"]):
        start = (2 if FETCH["list"] else 0) + (i // 2) * 6; e = t - start; row = {"title": title, "state": "waiting", "percent": 0, "error": "", "unlisted": False}
        stopped = FETCH["stop"] is not None and start > FETCH["stop"]
        if stopped: row["state"] = "cancelled"
        elif e < 0: pass
        elif e < 1: row["state"] = "searching"
        elif "hata" in title.lower(): row.update(state="failed", error="Video unavailable")
        elif e < 4: row.update(state="downloading", percent=int((e - 1) / 3 * 100))
        elif e < 5: row["state"] = "converting"
        elif e < 6: row["state"] = "saving"
        else: row["state"] = "done"
        rows.append(row)
    done = not opening and all(r["state"] in ("done", "failed", "cancelled") for r in rows)
    return {"job": "j1", "state": "done" if done else "opening" if opening else "running", "opening": FETCH["list"] if opening else "",
            "notes": [], "stopping": FETCH["stop"] is not None and not done, "rows": rows}
COVERS = {}
FAVORITES = {"t03"}
PLAYED = []  # en son çalınan başta
LYRICS = ["Sabah olur, yollar açılır", "Bir ses gelir uzaklardan", "", "İstasyonda bekler herkes", "Tren gelir, zaman durur", "Bir ışık yanar pencerede", "Ben hâlâ buradayım"]
def with_user(t): return dict(t, UserData={"IsFavorite": t["Id"] in FAVORITES, "PlayCount": PLAYED.count(t["Id"])}, NormalizationGain=-6.0 if t["Id"] == "t00" else None)
LOG = open(os.path.join(HERE, "requests.log"), "a")

class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def send(self, code, obj=None, raw=None, ctype="application/json"):
        body = raw if raw is not None else json.dumps(obj if obj is not None else {}).encode()
        self.send_response(code); self.send_header("Content-Type", ctype); self.send_header("Content-Length", str(len(body))); self.end_headers()
        if self.command != "HEAD": self.wfile.write(body)
    def authed(self, q):
        h = self.headers.get("Authorization", "")
        return ('Token="%s"' % TOKEN) in h, q.get("api_key", [""])[0] == TOKEN
    def handle_any(self):
        u = urlparse(self.path); q = parse_qs(u.query); p = u.path
        n = int(self.headers.get("Content-Length") or 0); body = self.rfile.read(n) if n else b""
        hdr, key = self.authed(q)
        LOG.write("%s %s auth_header=%s api_key=%s device=%s range=%s\n" % (self.command, self.path.replace(TOKEN, "<token>"), hdr, key, 'Device="iOS"' in self.headers.get("Authorization", ""), self.headers.get("Range"))); LOG.flush()
        if p == "/System/Info/Public": return self.send(200, {"ServerName": "mock"})
        if p == "/Users/AuthenticateByName":
            d = json.loads(body or b"{}")
            if not d.get("Pw"): return self.send(401)
            return self.send(200, {"AccessToken": TOKEN, "User": {"Id": "u1", "Name": d.get("Username", "")}})
        if not (hdr or key): return self.send(401)
        if p == "/oxitune/download" and self.command == "POST":
            d = json.loads(body or b"{}"); lines = [l.strip() for l in d.get("text", "").splitlines() if l.strip() and not l.strip().startswith("#")]
            if not lines: return self.send(400, {"error": "liste bos"})
            if FETCH and fetch_status()["state"] != "done": return self.send(409, {"error": "indirme suruyor"})
            titles = []; lists = [l for l in lines if "list=" in l or "spotify.com/playlist" in l]
            for l in lines: titles += ["Liste Şarkısı 1", "Liste Şarkısı 2", "Liste Şarkısı 3"] if l in lists else [l.title()]
            FETCH.clear(); FETCH.update(at=time.time(), titles=titles, list=lists[0] if lists else "", stop=None)
            LOG.write("  indirme %d satir liste=%r\n" % (len(lines), d.get("playlistId"))); LOG.flush()
            return self.send(200, {"job": "j1"})
        if p == "/oxitune/download": return self.send(200, fetch_status())
        if p == "/oxitune/download/stop":
            if FETCH and FETCH["stop"] is None: FETCH["stop"] = time.time() - FETCH["at"]
            return self.send(200, {})
        if p == "/Sessions/Logout": return self.send(204, raw=b"")
        if p == "/Users/Me": return self.send(200, {"Id": "u1", "Name": "deneme"})
        if p == "/Library/Media/Updated":
            # Gerçek yükleme hizmeti yeni dosyayı haber verir: Sanatçı/Albüm/Şarkı.mp3 kitaplığa eklenir.
            for u in json.loads(body or b"{}").get("Updates", []):
                parts = re.split(r"[\\/]", u.get("Path", ""))
                if len(parts) >= 3:
                    t = {"Id": "n%03d" % len(TRACKS), "Name": os.path.splitext(parts[-1])[0], "Type": "Audio", "Artists": [parts[-3]], "AlbumArtist": parts[-3], "Album": parts[-2],
                         "AlbumId": "a1", "AlbumPrimaryImageTag": "x", "ImageTags": {}, "RunTimeTicks": TICKS, "Genres": [], "Path": u["Path"]}
                    TRACKS.append(t); BYID[t["Id"]] = t
                    LOG.write("  kitapliga eklendi %s\n" % u["Path"]); LOG.flush()
            return self.send(204, raw=b"")
        m = re.match(r"^/Items/([^/]+)/Images/Primary$", p)
        if m and self.command in ("POST", "DELETE"):
            if self.command == "POST":
                import base64
                COVERS[m.group(1)] = base64.b64decode(body)
                LOG.write("  kapak %s %d bayt tur=%s jpeg=%s\n" % (m.group(1), len(COVERS[m.group(1)]), self.headers.get("Content-Type"), COVERS[m.group(1)][:2] == b"\xff\xd8")); LOG.flush()
            else:
                COVERS.pop(m.group(1), None)
            return self.send(204, raw=b"")
        if m and m.group(1) in COVERS: return self.send(200, raw=COVERS[m.group(1)], ctype="image/jpeg")
        if m:
            i = m.group(1)
            for al in ALBUMS:
                if al[0] == i: return self.send(200, raw=png(al[3]), ctype="image/png")
            return self.send(404)
        m = re.match(r"^/Audio/([^/]+)/(universal|stream|stream\.mp3)$", p)
        if m:
            data = open(AUDIO, "rb").read(); rng = self.headers.get("Range")
            if rng:
                a, b = re.match(r"bytes=(\d*)-(\d*)", rng).groups(); a = int(a or 0); b = int(b) if b else len(data) - 1
                part = data[a:b + 1]
                self.send_response(206); self.send_header("Content-Type", "audio/mp4"); self.send_header("Accept-Ranges", "bytes")
                self.send_header("Content-Range", "bytes %d-%d/%d" % (a, b, len(data))); self.send_header("Content-Length", str(len(part))); self.end_headers(); self.wfile.write(part); return
            self.send_response(200); self.send_header("Content-Type", "audio/mp4"); self.send_header("Accept-Ranges", "bytes"); self.send_header("Content-Length", str(len(data))); self.end_headers()
            if self.command != "HEAD": self.wfile.write(data)
            return
        m = re.match(r"^/Playlists/([^/]+)/Items$", p)
        if m:
            pl = PLAYLISTS.get(m.group(1))
            if not pl: return self.send(404)
            if self.command == "GET":
                return self.send(200, {"Items": [dict(with_user(BYID[t]), PlaylistItemId=e) for e, t in pl["items"]]})
            if self.command == "POST":
                for t in q.get("ids", [""])[0].split(","):
                    if t in BYID: pl["items"].append((uuid.uuid4().hex, t))
                return self.send(204, raw=b"")
            if self.command == "DELETE":
                gone = q.get("entryIds", [""])[0].split(",")
                pl["items"] = [x for x in pl["items"] if x[0] not in gone]
                return self.send(204, raw=b"")
        if p == "/Playlists" and self.command == "POST":
            d = json.loads(body); i = "p" + uuid.uuid4().hex[:6]
            PLAYLISTS[i] = {"Name": d["Name"], "items": [(uuid.uuid4().hex, t) for t in d.get("Ids", []) if t in BYID]}
            return self.send(200, {"Id": i})
        m = re.match(r"^/Playlists/([^/]+)$", p)
        if m and self.command == "POST":
            PLAYLISTS[m.group(1)]["Name"] = json.loads(body)["Name"]; return self.send(204, raw=b"")
        m = re.match(r"^/Items/([^/]+)$", p)
        if m and self.command == "DELETE":
            PLAYLISTS.pop(m.group(1), None); return self.send(204, raw=b"")
        m = re.match(r"^/Sessions/Playing(/Progress|/Stopped)?$", p)
        if m:
            d = json.loads(body or b"{}")
            LOG.write("  bildirim %s %s ticks=%s paused=%s\n" % (m.group(1) or "/Start", d.get("ItemId"), d.get("PositionTicks"), d.get("IsPaused"))); LOG.flush()
            if m.group(1) == "/Stopped" and d.get("PositionTicks", 0) >= TICKS * 0.9: PLAYED.insert(0, d.get("ItemId"))
            return self.send(204, raw=b"")
        m = re.match(r"^/UserFavoriteItems/([^/]+)$", p)
        if m:
            (FAVORITES.add if self.command == "POST" else FAVORITES.discard)(m.group(1)); return self.send(200, {"IsFavorite": self.command == "POST"})
        m = re.match(r"^/Audio/([^/]+)/Lyrics$", p)
        if m:
            if m.group(1) not in ("t03", "t00"): return self.send(404)
            synced = m.group(1) == "t03"
            return self.send(200, {"Lyrics": [dict({"Text": x}, **({"Start": int(i * 2.5 * 10_000_000)} if synced else {})) for i, x in enumerate(LYRICS)]})
        if p == "/Items":
            kind = q.get("includeItemTypes", [""])[0]
            if kind == "Playlist":
                return self.send(200, {"Items": [{"Id": i, "Name": pl["Name"], "ChildCount": len(pl["items"]), "RunTimeTicks": TICKS * len(pl["items"]), "ImageTags": ({"Primary": str(len(COVERS[i]))} if i in COVERS else {})} for i, pl in PLAYLISTS.items()]})
            if kind == "MusicAlbum":
                return self.send(200, {"Items": [{"Id": a[0], "Name": a[1], "AlbumArtist": a[2], "ChildCount": 4, "RunTimeTicks": TICKS * 4} for a in ALBUMS]})
            items = sorted(TRACKS, key=lambda t: t["Name"])
            if "parentId" in q: items = [t for t in items if t["AlbumId"] == q["parentId"][0]]
            if "searchTerm" in q: items = [t for t in items if q["searchTerm"][0].lower() in (t["Name"] + " " + t["Artists"][0]).lower()]
            if q.get("limit", [""])[0] == "0": return self.send(200, {"Items": [], "TotalRecordCount": len(items)})
            flt = q.get("filters", [""])[0]; by = q.get("sortBy", [""])[0]
            if flt == "IsFavorite": items = [t for t in items if t["Id"] in FAVORITES]
            if flt == "IsPlayed": items = [t for t in items if t["Id"] in PLAYED]
            if by == "PlayCount": items = sorted(items, key=lambda t: -PLAYED.count(t["Id"]))
            if by == "DatePlayed": items = sorted(items, key=lambda t: PLAYED.index(t["Id"]))
            if by == "DateCreated": items = list(reversed(TRACKS))
            return self.send(200, {"Items": [with_user(t) for t in items], "TotalRecordCount": len(items)})
        self.send(404)
    do_GET = do_POST = do_DELETE = do_HEAD = handle_any

# Yükleme hizmeti gerçekte ayrı bir kapıdadır; uygulama http adreslerde 4041'e gider.
# Gerçek hizmet aynı makinede denenecekse: OXITUNE_MOCK_NO_UPLOAD=1 ile bu kapı açılmaz.
if not os.environ.get("OXITUNE_MOCK_NO_UPLOAD"):
    threading.Thread(target=ThreadingHTTPServer(("127.0.0.1", 4041), H).serve_forever, daemon=True).start()
ThreadingHTTPServer(("127.0.0.1", 8099), H).serve_forever()
