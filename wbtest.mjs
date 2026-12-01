// 命令行入口：node wbtest.mjs "测试语句" [专家名]
import fs from 'node:fs';
import path from 'node:path';
import { runTest, StepError } from './lib/automation.mjs';

const dir = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
const cfg = JSON.parse(fs.readFileSync(path.join(dir, 'config.json'), 'utf8'));

const args = process.argv.slice(2);
const prompt = args[0] || cfg.prompts?.[0] || '';
const expert = args[1] || cfg.expert;

if (!prompt) {
  console.error('用法: node wbtest.mjs "测试语句" [专家名]');
  process.exit(2);
}

try {
  const res = await runTest({ expert, prompt, port: cfg.cdpPort, log: (m) => console.log('[wbtest] ' + m) });
  console.log('\n================ 提问 ================');
  console.log(res.prompt);
  console.log('\n================ 回答 ================');
  console.log(res.answer);
  console.log('\n用时 ' + (res.ms / 1000).toFixed(1) + 's');
} catch (e) {
  if (e instanceof StepError) {
    console.error('\n[wbtest] 失败于步骤 ' + e.step + '：' + e.message + (e.hint ? '\n提示：' + e.hint : ''));
  } else {
    console.error('\n[wbtest] 失败：' + (e && e.message ? e.message : e));
  }
  process.exit(1);
}
