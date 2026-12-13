const {chromium} = require(process.env.PLAYWRIGHT_MODULE || 'playwright');
const assert = require('node:assert/strict');
const path = require('node:path');

async function capture() {
 const browser = await chromium.launch({channel:'chrome', headless:true});
 try {
  for (const lang of ['cn','en']) {
   const en = lang === 'en';
   const page = await browser.newPage({viewport:{width:1280,height:900}});
   const errors = [];
   page.on('pageerror', error => errors.push(error.message));
   await page.goto(`http://127.0.0.1:${process.env.DOCS_PORT || 1437}/bench/docs.html?lang=${lang}&runtime-settings`);
   await page.locator('.sidebar-settings').click();
   await page.locator('.settings-nav').getByRole('button',{name:en ? 'File settings' : '文件设置',exact:true}).click();
   await page.getByText(en ? 'Advanced runtime settings' : '高级运行参数',{exact:true}).click();
   const input = page.getByRole('spinbutton',{name:en ? 'Concurrent PDF pages for answer models' : '大模型 PDF 并行页数',exact:true});
   await input.waitFor();
   assert.equal(await input.inputValue(),'1');
   assert.equal(await input.getAttribute('min'),'1');
   assert.equal(await input.getAttribute('max'),'4');
   await input.locator('xpath=ancestor::details').evaluate(details => details.scrollIntoView({block:'start'}));
   await page.locator('.settings-nav').evaluate(nav => { nav.scrollTop = 0; });
   const output = process.env.DOCS_OUTPUT_DIR || 'docs-site/public/images';
   await page.locator('.settings-dialog').screenshot({path:path.resolve(output,`product-runtime-${lang}.png`),animations:'disabled'});
   assert.deepEqual(errors,[]);
   await page.close();
  }
 } finally {
  await browser.close();
 }
}

capture().catch(error => {
 console.error(error);
 process.exitCode = 1;
});
