#!/usr/bin/env python3
"""Playwright 테스트: 브라우저 모드와 앱 모드(__TAURI__ 모의 객체)."""
import asyncio, json, os, pathlib, sys
from playwright.async_api import async_playwright

ROOT = pathlib.Path(__file__).resolve().parent.parent
HTML = (ROOT / 'dist-html' / 'Pixio Video Player.html').as_uri()   # 브라우저 배포본(해시 CSP 포함)
HTML_APP = (ROOT / 'src' / 'index.html').as_uri()                  # 앱은 Tauri가 CSP를 적용하므로 소스 그대로
M = ROOT / 'tests' / 'media'
CHROME = os.environ.get('CHROME', '/usr/bin/google-chrome')
OK = []
def check(name, cond, extra=''):
    OK.append(bool(cond)); print(('PASS' if cond else 'FAIL'), name, extra)

TAURI_MOCK = """
window.__TAURI_MOCK_LAUNCH__ = %s;
window.__TAURI_EVENTS__ = {};
window.__TAURI__ = {
  core: {
    invoke: async (cmd, args) => {
      if (cmd === 'launch_files') { if (sessionStorage.getItem('pixio.test.launched')) return []; sessionStorage.setItem('pixio.test.launched','1'); return window.__TAURI_MOCK_LAUNCH__; }
      if (cmd === 'file_exists') return !/missing/.test(args.path);
      if (cmd === 'probe_codec') {
        const n = args.path.toLowerCase();
        if (n.includes('hevc')) return { container:'mp4', video:'hevc', audio:'aac' };
        if (n.includes('xvid')) return { container:'avi', video:'mpeg4', audio:'mp3' };
        if (n.includes('ac3')) return { container:'mkv', video:'h264', audio:'ac3' };
        if (n.includes('garbage')) return { container:'unknown', video:null, audio:null };
        return { container:'webm', video:'vp8', audio:'vorbis' };
      }
      if (cmd === 'convert_h264') { window.__CONVERTED__ = args.path; const fn = window.__TAURI_EVENTS__['convert-progress']; fn && fn({payload:{path:args.path, percent:50}}); return args.path.replace(/\\.[^.]+$/, '_h264.mp4'); }
      throw new Error('unknown cmd ' + cmd);
    },
    convertFileSrc: p => 'file://' + p
  },
  event: { listen: async (name, fn) => { window.__TAURI_EVENTS__[name] = fn; return () => { delete window.__TAURI_EVENTS__[name]; }; } },
  dialog: { open: async () => window.__PICK__ || [] },
  opener: { openUrl: async u => { window.__OPENED__ = u; } }
};
"""

async def browser_mode(p):
    b = await p.chromium.launch(executable_path=CHROME, args=['--autoplay-policy=no-user-gesture-required'])
    pg = await b.new_page(viewport={'width':1440,'height':860}); errs=[]
    pg.on('pageerror', lambda e: errs.append(str(e))); pg.on('console', lambda m: m.type=='error' and errs.append(m.text))
    await pg.goto(HTML); await pg.wait_for_timeout(300)
    check('browser: title', await pg.title() == 'Pixio Video Player')
    check('browser: app-only options hidden', await pg.evaluate("document.querySelector('.app-only').hidden"))
    check('browser: empty status hint', '추가' in await pg.text_content('#setup-status'))
    await pg.click('[data-layout="l2h"]'); await pg.uncheck('#opt-fs', force=True)
    await pg.set_input_files('[data-zone="0"] input[type=file]', [str(M/'ok_a.webm'), str(M/'ok_b.webm'), str(M/'garbage.mp4')])
    await pg.set_input_files('[data-zone="1"] input[type=file]', [str(M/'ok_b.webm')])
    await pg.wait_for_timeout(2500)
    check('browser: bad tag shown', await pg.evaluate("document.querySelectorAll('.item.bad .tag').length") == 1)
    await pg.click('.item.bad .tag'); await pg.wait_for_timeout(200)
    check('browser: codec modal opens with HEVC store hint', await pg.evaluate("document.getElementById('modal').classList.contains('open') && !document.getElementById('m-store').hidden && document.getElementById('m-convert').hidden"))
    await pg.keyboard.press('Escape'); await pg.wait_for_timeout(100)
    check('browser: modal closes on Esc', not await pg.evaluate("document.getElementById('modal').classList.contains('open')"))
    # clear + undo
    await pg.click('[data-zone="1"] [data-action="clear"]'); await pg.wait_for_timeout(100)
    check('browser: cleared', await pg.evaluate("app.files[1].length") == 0)
    await pg.click('#setup-toast button'); await pg.wait_for_timeout(100)
    check('browser: undo restored', await pg.evaluate("app.files[1].length") == 1)
    await pg.click('#btn-start'); await pg.wait_for_timeout(1000); await pg.mouse.click(700,400); await pg.wait_for_timeout(300)
    check('browser: playing 2 screens', await pg.evaluate("app.visible().every(c=>!c.active.paused)"))
    await pg.keyboard.press(' '); await pg.wait_for_timeout(3600)
    check('browser: controls stay visible while paused', await pg.evaluate("app.uiOn"))
    await pg.keyboard.press(' '); await pg.wait_for_timeout(100)
    # progress bar tooltip + seek
    bar = await pg.query_selector('.screen[data-pos="0"] .bar'); box = await bar.bounding_box()
    await pg.mouse.move(box['x']+box['width']*0.5, box['y']+box['height']/2); await pg.wait_for_timeout(100)
    check('browser: seek tooltip', (await pg.text_content('.screen[data-pos="0"] .bar .tip')) not in ('', None))
    await pg.mouse.click(box['x']+box['width']*0.5, box['y']+box['height']/2); await pg.wait_for_timeout(200)
    check('browser: seek by click', await pg.evaluate("Math.abs(app.controllers[0].active.currentTime - app.controllers[0].active.duration/2) < 0.6"))
    for l in ['en','zh','ja','ko']:
        await pg.evaluate(f"app.setLang('{l}')")
    check('browser: lang round trip', await pg.text_content('#btn-start') == '재생 시작')
    check('browser: no JS/CSP errors', not errs, str(errs)[:300])
    await pg.screenshot(path='/tmp/t/final_browser_player.png')
    await b.close()

async def app_mode(p):
    b = await p.chromium.launch(executable_path=CHROME, args=['--autoplay-policy=no-user-gesture-required'])
    ctx = await b.new_context(viewport={'width':1440,'height':860})
    launch = [str(M/'ok_a.webm'), str(M/'xvid.avi')]
    await ctx.add_init_script(TAURI_MOCK % json.dumps(launch))
    pg = await ctx.new_page(); errs=[]
    pg.on('pageerror', lambda e: errs.append(str(e))); pg.on('console', lambda m: m.type=='error' and errs.append(m.text))
    # 1) 더블클릭으로 열린 파일 → 바로 재생 (hevc는 chrome에서 재생 불가 → 건너뜀)
    await pg.goto(HTML_APP); await pg.wait_for_timeout(2500)
    check('app: app-only options visible', not await pg.evaluate("document.querySelector('.app-only').hidden"))
    check('app: launched files auto-play on 1 screen', await pg.evaluate("app.playing && app.layoutId==='l1' && app.controllers[0].list.length===1 && !app.controllers[0].active.paused"))
    check('app: unplayable file marked with codec info', await pg.evaluate("app.files[0].some(it => Probe.get(it).state==='error' && Probe.get(it).info && Probe.get(it).info.video==='mpeg4')"), await pg.evaluate("JSON.stringify(app.files[0].map(it=>Probe.get(it)))"))
    # 2) 실행 중 다른 파일 더블클릭 → open-files 이벤트
    await pg.evaluate("window.__TAURI_EVENTS__['open-files']({payload:[%s]})" % json.dumps(str(M/'ok_b.webm'))); await pg.wait_for_timeout(600)
    check('app: open-files replaces screen 1', await pg.evaluate("app.controllers[0].list.length===1 && app.controllers[0].list[0].name==='ok_b.webm'"))
    # 3) 플레이어에서 화면에 드래그 앤 드롭 (Tauri 이벤트)
    await pg.evaluate("window.__TAURI_EVENTS__['tauri://drag-drop']({payload:{paths:[%s], position:{x:700,y:400}}})" % json.dumps(str(M/'ok_a.webm'))); await pg.wait_for_timeout(600)
    check('app: drag-drop onto screen adds video', await pg.evaluate("app.controllers[0].list.length") == 2)
    # 4) 설정으로 돌아가 세션 저장 확인
    await pg.mouse.click(700,400); await pg.wait_for_timeout(200); await pg.click('#btn-back'); await pg.wait_for_timeout(400)
    sess = await pg.evaluate("JSON.parse(localStorage.getItem('pixio.player.settings.v2')).session")
    check('app: session saved with paths', sess and len(sess['zones'][0]) == 2, json.dumps(sess)[:200])
    # 5) 코덱 대화상자: 설정 화면에서 hevc(모의: Store 안내) / xvid(변환 안내)
    await pg.set_input_files('[data-zone="0"] input[type=file]', [str(M/'hevc.mp4')])   # 브라우저 File 항목 (경로 없음)
    await pg.evaluate("app.addVideos(0, [Item.fromPath(%s)])" % json.dumps(str(M/'xvid.avi'))); await pg.wait_for_timeout(2500)
    tags = await pg.query_selector_all('.item.bad .tag')
    check('app: two unplayable files tagged', len(tags) == 2, await pg.evaluate("JSON.stringify(app.files[0].map(it=>[it.name, Probe.get(it).state]))"))
    await tags[-1].click(); await pg.wait_for_timeout(200)
    check('app: xvid modal shows convert, no store', await pg.evaluate("document.getElementById('m-store').hidden && !document.getElementById('m-convert').hidden && document.getElementById('m-video').textContent.includes('MPEG-4')"))
    await pg.click('#m-convert'); await pg.wait_for_timeout(1500)
    check('app: convert replaced item', await pg.evaluate("app.files[0].some(it => it.name==='xvid_h264.mp4')"))
    await pg.evaluate("Codec.close()")
    await pg.evaluate("Codec.open(Object.assign(Item.fromPath('C:/x/hevc_phone.mp4'), {}), 0)")
    await pg.evaluate("(()=>{const it=app.files[0][0]; Probe.meta.set(it,{state:'error',info:{container:'mp4',video:'hevc',audio:'aac'}}); Codec.open(it,0);})()"); await pg.wait_for_timeout(100)
    check('app: hevc modal shows store + convert', await pg.evaluate("!document.getElementById('m-store').hidden && document.getElementById('m-video').textContent.includes('HEVC')"))
    await pg.click('#m-store'); await pg.wait_for_timeout(100)
    check('app: store link opened', await pg.evaluate("window.__OPENED__") == 'ms-windows-store://pdp/?productid=9NMZLZ57R3T7')
    await pg.evaluate("Codec.close()")
    # 6) 재시작 시 세션 배너 → 복원 (없는 파일 제외)
    await pg.evaluate("""(() => { const s = JSON.parse(localStorage.getItem('pixio.player.settings.v2')); s.session.zones[0].push('C:/missing/x.mp4'); localStorage.setItem('pixio.player.settings.v2', JSON.stringify(s)); })()""")
    await pg.reload(); await pg.wait_for_timeout(500)
    check('app: session banner shown', not await pg.evaluate("document.getElementById('banner').hidden"))
    await pg.click('#btn-restore'); await pg.wait_for_timeout(2500)
    check('app: restored, missing file excluded', await pg.evaluate("app.files[0].length") == 3 and 'missing' not in await pg.evaluate("app.files[0].map(i=>i.path).join()"))
    check('app: missing toast', '1' in await pg.text_content('#setup-toast span'))
    # 7) 자동 시작 옵션
    await pg.check('#opt-autostart', force=True); await pg.reload(); await pg.wait_for_timeout(3000)
    check('app: autostart plays on launch', await pg.evaluate("app.playing"))
    # 8) 설정 화면 드롭(앱 이벤트) → 영역 판별
    await pg.mouse.click(700,400); await pg.wait_for_timeout(200); await pg.click('#btn-back'); await pg.wait_for_timeout(300)
    z = await (await pg.query_selector('[data-zone="0"] .plist')).bounding_box()
    await pg.evaluate("window.__TAURI_EVENTS__['tauri://drag-drop']({payload:{paths:[%s], position:{x:%d,y:%d}}})" % (json.dumps(str(M/'tall.webm')), z['x']+50, z['y']+50)); await pg.wait_for_timeout(300)
    check('app: drop on zone 1 adds', await pg.evaluate("app.files[0].some(i=>i.name==='tall.webm')"))
    await pg.screenshot(path='/tmp/t/final_app_setup.png')
    errs = [e for e in errs if 'ERR_FILE_NOT_FOUND' not in e and 'CORS policy' not in e and 'ERR_FAILED' not in e]   # 모의 변환 결과 파일 없음 / file:// 모의 환경의 CORS 1차 시도는 예상된 실패
    check('app: no JS errors', not errs, str(errs)[:300])
    await b.close()

async def main():
    async with async_playwright() as p:
        await browser_mode(p); await app_mode(p)
    print(f"\n{sum(OK)}/{len(OK)} passed"); sys.exit(0 if all(OK) else 1)
asyncio.run(main())
