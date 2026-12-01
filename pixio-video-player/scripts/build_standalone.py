#!/usr/bin/env python3
"""src/index.html → 브라우저용 단일 파일 'Pixio Video Player.html'
스크립트 해시 기반 CSP를 삽입해 파일 변조 시 실행되지 않게 한다."""
import base64, hashlib, pathlib, re

root = pathlib.Path(__file__).resolve().parent.parent
src = (root / "src" / "index.html").read_text(encoding="utf-8")
m = re.search(r"<script>(.*?)</script>", src, re.S)
h = base64.b64encode(hashlib.sha256(m.group(1).encode("utf-8")).digest()).decode()
csp = (f"default-src 'none'; script-src 'sha256-{h}'; style-src 'unsafe-inline'; img-src data: blob:; "
       "media-src blob:; connect-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'")
out = src.replace('<meta charset="UTF-8">', f'<meta charset="UTF-8">\n<meta http-equiv="Content-Security-Policy" content="{csp}">', 1)
dist = root / "dist-html"
dist.mkdir(exist_ok=True)
(dist / "Pixio Video Player.html").write_text(out, encoding="utf-8")
print("written:", dist / "Pixio Video Player.html")
print("sha256(script):", h)
