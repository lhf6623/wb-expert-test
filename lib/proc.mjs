// WorkBuddy 进程探测。
// 换电脑后 tasklist 可能因为 PATH 被裁剪、AppLocker/杀软拦截而跑不起来，
// 原来只认 tasklist，一旦它失败界面就永远显示「未启动」。这里按顺序兜底，并记录失败原因。
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const CACHE = { running: false, via: '', conclusive: false, errors: [], at: 0 };

function tasklistProbe(exec) {
  const alt = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tasklist.exe');
  const errors = [];
  for (const cmd of [alt, 'tasklist']) {
    try {
      const out = exec(cmd, ['/FI', 'IMAGENAME eq WorkBuddy.exe', '/NH', '/FO', 'CSV'], {
        encoding: 'utf8', windowsHide: true, timeout: 8000, maxBuffer: 4 * 1024 * 1024,
      }) || '';
      // 命令跑通了，匹配与否就是可靠结论（/NH /FO CSV 只会输出匹配到的进程）
      const ok = /WorkBuddy\.exe/i.test(out);
      return { ok, via: 'tasklist', conclusive: true, errors: ok ? [] : ['tasklist: 没有匹配的 WorkBuddy.exe 进程'] };
    } catch (e) {
      errors.push(path.basename(cmd) + ': ' + (e.code || e.message));
    }
  }
  return { ok: false, via: '', conclusive: false, errors };
}

function powershellProbe(exec) {
  try {
    const script = [
      "$p = @(Get-Process -Name 'WorkBuddy*' -ErrorAction SilentlyContinue)",
      "if ($p.Count -eq 0) { $p = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -like '*\WorkBuddy.exe' }) }",
      "'COUNT=' + $p.Count",
    ].join('; ');
    const out = exec('powershell', ['-NoProfile', '-NonInteractive', '-Command', script], {
      encoding: 'utf8', windowsHide: true, timeout: 15000, maxBuffer: 1024 * 1024,
    }) || '';
    const m = out.match(/COUNT=(\d+)/);
    if (!m) return { ok: false, via: '', conclusive: false, errors: ['powershell: 输出无法识别'] };
    const ok = Number(m[1]) > 0;
    return { ok, via: 'powershell', conclusive: true, errors: ok ? [] : ['powershell: 没有 WorkBuddy 进程'] };
  } catch (e) {
    return { ok: false, via: '', conclusive: false, errors: ['powershell: ' + (e.code || e.message)] };
  }
}

export function detectWorkBuddyProcess({ force = false, exec = execFileSync } = {}) {
  if (!force && Date.now() - CACHE.at < 3000) return CACHE;
  const errors = [];
  let r = tasklistProbe(exec);
  errors.push(...r.errors);
  // tasklist 是「跑不起来」而不是「明确没有」时才动用 powershell，避免每轮都起一个 PS 进程
  if (!r.ok && !r.conclusive) {
    const p = powershellProbe(exec);
    errors.push(...p.errors);
    if (p.ok || p.conclusive) r = p;
  }
  CACHE.running = r.ok;
  CACHE.via = r.via;
  CACHE.conclusive = r.conclusive;
  CACHE.errors = errors;
  CACHE.at = Date.now();
  return CACHE;
}
