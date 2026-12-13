// @vitest-environment jsdom
import {expect,it,describe} from 'vitest';
import {renderMarkdown,renderAnswer} from '../src/lib/markdown';
import {splitMarkdown} from '../src/lib/markdown-chunks';
import {renderMathHtml} from '../src/lib/math';
import {highlightDocument} from '../src/lib/search-highlights';
import type {Candidate} from '../src/lib/types';

const B=String.fromCharCode(92);
const render=(text:string)=>new DOMParser().parseFromString(renderMarkdown(text),'text/html');
const candidate=(id:number):Candidate=>({id,document_id:id,path:`/doc${id}.md`,title:`doc${id}`,heading:'h',content:'c',start_line:1,end_line:1,source_ranges:[],bm25:1,score:1,order:id,hash:`h${id}`} as Candidate);

describe('inline math', () => {
 it('renders $…$ as KaTeX with the TeX kept on the wrapper', () => {
  const doc=render('The threshold is $V_{th} = V_{GS} - V_T$ for the device.');
  const inline=doc.querySelector('.math-inline');
  expect(inline).not.toBeNull();
  expect(inline!.getAttribute('data-tex')).toBe('V_{th} = V_{GS} - V_T');
  expect(inline!.querySelector('.katex')).not.toBeNull();
  expect(inline!.querySelector('math')).not.toBeNull();
  // The visible layer holds rendered glyphs; MathML keeps the TeX for readers.
  const visible=inline!.querySelector('.katex-html')!;
  expect(visible.textContent).not.toContain('{th}');
  expect(visible.textContent).not.toContain('$');
  expect(doc.querySelector('em')).toBeNull();
 });

 it(`renders the ${B}(…${B}) form that models emit`, () => {
  const doc=render(`Paren style ${B}(E = mc^2${B}) here.`);
  expect(doc.querySelector('.math-inline')?.getAttribute('data-tex')).toBe('E = mc^2');
 });

 it('keeps currency, prompt and code samples as text', () => {
  for (const text of ['It costs $5 and $10 in total.','Run $HOME/bin/tool now.','Inline `$x$` stays code.','```\n$x = 1$\n```']) {
   expect(render(text).querySelector('.math-inline'), text).toBeNull();
  }
 });

 it('keeps adjacent shell variables literal inside inline code', () => {
  const doc=render('Use `$HOME/$USER` for the directory.');
  expect(doc.querySelector('.math-inline')).toBeNull();
  expect(doc.querySelector('code')?.textContent).toBe('$HOME/$USER');
 });

 it('keeps page-footers and bare numbers as text', () => {
  for (const text of ['|Figure 3.1| The bonding wire connection. *$.04$','It costs $1,000$ per wafer.']) {
   expect(render(text).querySelector('.math-inline'), text).toBeNull();
  }
  // Real math keeps working, including single symbols and expressions.
  expect(render('$2+2$').querySelector('.math-inline')).not.toBeNull();
  expect(render('$x$').querySelector('.math-inline')).not.toBeNull();
 });

 it('keeps escaped dollars literal', () => {
  const doc=render(`A literal ${B}$x${B}$ stays text.`);
  expect(doc.querySelector('.math-inline')).toBeNull();
  expect(doc.body.textContent).toContain('$x$');
 });

 it.each([String.raw`_{2}^{3}He`,String.raw`^{14}C`,String.raw`x\_`])('renders valid scripts and escaped symbols: %s', tex => {
  const doc=render(`$${tex}$`);
  expect(doc.querySelector('.math-inline')?.getAttribute('data-tex')).toBe(tex);
  expect(doc.querySelector('.katex')).not.toBeNull();
  expect(doc.querySelector('.katex-error')).toBeNull();
 });
});

describe('display math', () => {
 it('keeps a $$ block with blank lines as one node', () => {
  const tex=`${B}begin{aligned}\nx &= 1\n\ny &= 2\n${B}end{aligned}`;
  const doc=render(`$$\n${tex}\n$$`);
  const blocks=doc.querySelectorAll('.math-block');
  expect(blocks).toHaveLength(1);
  expect(blocks[0].getAttribute('data-tex')).toBe(tex);
  expect(blocks[0].querySelector('.katex-display')).not.toBeNull();
  expect(blocks[0].querySelector('.katex-error')).toBeNull();
 });

 it(`renders the ${B}[…${B}] form and same-line $$…$$`, () => {
  expect(render(`${B}[x^2${B}]`).querySelector('.math-block')).not.toBeNull();
  expect(render('$$x^2$$').querySelector('.math-block')).not.toBeNull();
 });

 it('renders a standalone align environment as one display formula', () => {
  const tex=String.raw`\begin{align*}
x &= 1 \\

y &= 2
\end{align*}`;
  const doc=render(tex);
  const block=doc.querySelector('.math-block');
  expect(block?.getAttribute('data-tex')).toBe(tex);
  expect(block?.querySelector('.katex-display')).not.toBeNull();
  expect(block?.querySelector('.katex-error')).toBeNull();
 });

 it(`keeps escaped citation brackets as text (${B}[1${B}], ${B}[2,3${B}])`, () => {
  expect(render(`${B}[1${B}]`).querySelector('.math-block')).toBeNull();
  expect(render(`${B}[2,3${B}]`).querySelector('.math-block')).toBeNull();
  expect(render(`${B}[1${B}]`).body.textContent).toContain('[1]');
 });

 it('keeps an unclosed $$ as text while an answer streams', () => {
  const doc=render('The cost is $$x = 1 and the rest');
  expect(doc.querySelector('.math-block')).toBeNull();
  expect(doc.body.textContent).toContain('$$x = 1');
 });

 it('keeps invalid TeX visible instead of throwing', () => {
  const doc=render(`$$${B}frac{1}{$$`);
  const block=doc.querySelector('.math-block');
  expect(block).not.toBeNull();
  expect(block!.getAttribute('data-tex')).toBe(`${B}frac{1}{`);
  expect(block!.querySelector('.katex-error')).not.toBeNull();
 });

 it('never renders links from TeX (trust disabled)', () => {
  const html=renderMathHtml(B+'href{javascript:alert(1)}{click}',false);
  // The TeX source may appear as annotation text, but never as a link target.
  expect(html).not.toMatch(/href\s*=\s*"javascript:/);
  expect(html).not.toContain('<a ');
  // KaTeX shows the rejected command instead of executing it.
  expect(html).toContain('mtext');
 });
});

describe('answers', () => {
 it('cites text but never inside formulas', () => {
  const html=renderAnswer(`Current is $I_D = ${B}text{see [1]}$ and the fact [1].`,[candidate(1)]).html;
  const doc=new DOMParser().parseFromString(html,'text/html');
  expect(doc.querySelectorAll('button.citation')).toHaveLength(1);
  expect(doc.querySelector('.math-inline')).not.toBeNull();
 });
});

describe('converted document runs', () => {
 it('keeps sub/sup runs instead of dropping or code-fencing them', () => {
  const inline=render('*e <sup>jωt</sup>dt* and V<sub>in</sub>');
  expect(inline.querySelector('sup')?.textContent).toBe('jωt');
  expect(inline.querySelector('sub')?.textContent).toBe('in');
  const block=render('<sup>j</sup> <u>C<sub>I</sub></u> (25.27)');
  expect(block.querySelector('pre')).toBeNull();
  expect(block.querySelector('sup')?.textContent).toBe('j');
  expect(block.querySelector('sub')?.textContent).toBe('I');
 });

 it('keeps an orphan script fragment literal', () => {
  expect(render('V$_{0}$ ¼ A sin ω t').querySelector('.math-inline')).toBeNull();
 });

 it.each(['_{0}','^2','_0^{2}'])('keeps script-only fragments literal: %s', tex => {
  const doc=render(`V$${tex}$`);
  expect(doc.querySelector('.math-inline')).toBeNull();
  expect(doc.body.textContent).toBe(`V$${tex}$`);
 });
});

describe('streaming chunks', () => {
 it('never splits a display formula across render pieces', () => {
  for (const [open,close] of [['$$','$$'],[`${B}[`,`${B}]`]]) {
   const text=`intro\n\n${open}\na = 1\n\nb = 2\n${close}\n\noutro`;
   const chunks=splitMarkdown(text,1);
   const holder=chunks.find(chunk=>text.slice(chunk.from,chunk.to).includes('a = 1'));
   expect(holder, text).toBeDefined();
   const piece=text.slice(holder!.from,holder!.to);
   expect(piece).toContain('b = 2');
  }
 });

 it('closes multi-line display formulas with trailing tags or punctuation so later paragraphs still chunk', () => {
  const body='$$\nx = 1\n$$ (1)\n\n'+('paragraph text '.repeat(10)+'\n\n').repeat(4);
  expect(splitMarkdown(body,1).length).toBe(5);
  const punctuated='\\[\nx = 1\n\\].\n\n'+('paragraph text '.repeat(10)+'\n\n').repeat(3);
  expect(splitMarkdown(punctuated,1).length).toBe(4);
 });
});

describe('extended math syntax and edge cases', () => {
 const outsideMath=(doc:Document)=>{
  const clone=doc.body.cloneNode(true) as HTMLElement;
  clone.querySelectorAll('.math-inline,.math-block').forEach(el=>el.remove());
  return clone.textContent??'';
 };

 it('renders inline $$…$$, inline \\[…\\], and trailing tags/punctuation without stray delimiters or cross-block swallowing', () => {
  const inlineDouble=render('The formula is $$E = mc^2$$ in physics.');
  expect(inlineDouble.querySelector('.math-inline')?.getAttribute('data-tex')).toBe('E = mc^2');
  expect(outsideMath(inlineDouble)).toBe('The formula is  in physics.');

  const inlineBracket=render(`The formula is ${B}[E = mc^2${B}] in physics.`);
  expect(inlineBracket.querySelector('.math-inline')?.getAttribute('data-tex')).toBe('E = mc^2');
  expect(outsideMath(inlineBracket)).toBe('The formula is  in physics.');

  const tagged=render('$$x = 1$$ (1)\n\nText between formulas.\n\n$$\ny = 2\n$$');
  expect(tagged.querySelector('.katex-error')).toBeNull();
  expect(tagged.querySelector('.math-inline')?.getAttribute('data-tex')).toBe('x = 1');
  expect(tagged.querySelector('.math-block')?.getAttribute('data-tex')).toBe('y = 2');
  expect(outsideMath(tagged)).toContain('Text between formulas.');
  expect(outsideMath(tagged)).not.toContain('$');

  const sameLine=render('$$a = 1$$ and $$b = 2$$');
  expect([...sameLine.querySelectorAll('.math-inline')].map(el=>el.getAttribute('data-tex'))).toEqual(['a = 1','b = 2']);
  expect(sameLine.querySelector('.katex-error')).toBeNull();

  const punctuated=render('$$\nE = mc^2\n$$.');
  expect(punctuated.querySelector('.math-inline')?.getAttribute('data-tex')).toBe('E = mc^2');
  expect(outsideMath(punctuated)).toBe('.');
 });

 it('renders \\[…\\] and align environments inside ordered lists', () => {
  const listBracket=render(`1. Formula:\n   ${B}[\n   x^2 + 1 = 0\n   ${B}]`);
  expect(listBracket.querySelector('.math-inline')?.getAttribute('data-tex')).toBe('x^2 + 1 = 0');
  expect(listBracket.querySelector('.katex-display')).not.toBeNull();
  expect(listBracket.querySelector('.katex-error')).toBeNull();

  const listAlign=render('1. System:\n   \\begin{align}\n   a &= 1 \\\\\n   b &= 2\n   \\end{align}');
  expect(listAlign.querySelector('.katex-display')).not.toBeNull();
  expect(listAlign.querySelector('.katex-error')).toBeNull();
 });

 it('renders symmetric inner-spaced $ x + y $, soft line breaks, and numeric inline math while protecting currency and skipped fragments', () => {
  const spaced=render('Value is $ x + y $ here.');
  expect(spaced.querySelector('.math-inline')?.getAttribute('data-tex')).toBe('x + y');

  const wrapped=render('The sum $a + b +\nc + d$ is real.');
  expect(wrapped.querySelector('.math-inline')?.getAttribute('data-tex')).toBe('a + b +\nc + d');

  const nums=render('Eigenvalues are $-1$, $0$, $1$, and $3.14$, or $1, 2, 3$.');
  expect([...nums.querySelectorAll('.math-inline')].map(el=>el.getAttribute('data-tex'))).toEqual(['-1','0','1','3.14','1, 2, 3']);

  const afterSkipped=render('V$_{0}$ or $V_1$ and 价格为 $50，$x > 50$。');
  expect([...afterSkipped.querySelectorAll('.math-inline')].map(el=>el.getAttribute('data-tex'))).toEqual(['V_1','x > 50']);
  expect(outsideMath(afterSkipped)).toContain('V$_{0}$ or ');
  expect(outsideMath(afterSkipped)).toContain('价格为 $50，');
 });

 it('handles escaped backslashes before \\) inside \\(…\\)', () => {
  const doc=render(String.raw`\(f(x) = \text{a \\) b}\)`);
  expect(doc.querySelector('.math-inline')?.getAttribute('data-tex')).toBe(String.raw`f(x) = \text{a \\) b}`);
 });

 it('does not fence angle-bracket expressions inside display math as raw HTML', () => {
  const doc=render('$$\n<a, b> = \\sum_i a_i b_i\n$$');
  const block=doc.querySelector('.math-block');
  expect(block?.getAttribute('data-tex')).toBe('<a, b> = \\sum_i a_i b_i');
  expect(block?.textContent).not.toContain('sag-raw');
  expect(doc.querySelector('pre')).toBeNull();
 });

 it('preserves Markdown tables containing unescaped pipes inside math spans', () => {
  const doc=render('| Name | Formula |\n| --- | --- |\n| Abs | $|x|$ |\n| Or | $a || b$ |\n| Energy | $$E = mc^2$$ |\n# After Table');
  const rows=doc.querySelectorAll('table tr');
  expect(rows).toHaveLength(4);
  expect([...doc.querySelectorAll('table .math-inline')].map(el=>el.getAttribute('data-tex'))).toEqual(['|x|','a || b','E = mc^2']);
  expect(doc.querySelector('h1')?.textContent).toBe('After Table');
  expect(outsideMath(doc)).not.toContain('$');

  // Multi-column currency rows must keep their column separators intact.
  const prices=render('| Item | Min | Max |\n| --- | --- | --- |\n| Widget | $5 | $10 |');
  expect(prices.querySelectorAll('table tr')).toHaveLength(2);
  expect([...prices.querySelectorAll('table td')].map(el=>el.textContent?.trim())).toEqual(['Widget','$5','$10']);
  expect(prices.querySelector('.math-inline')).toBeNull();
 });

 it('renders standalone aligned/cases environments and normalizes multline/eqnarray/flalign/subequations without KaTeX errors', () => {
  const cases=[
   String.raw`\begin{aligned}
a &= 1 \\
b &= 2
\end{aligned}`,
   String.raw`\begin{cases}
x & x > 0 \\
0 & x \le 0
\end{cases}`,
   String.raw`$$
\begin{multline}
a + b \\
+ c
\end{multline}
$$`,
   String.raw`$$
\begin{eqnarray}
a &=& b \\
c &=& d
\end{eqnarray}
$$`,
   String.raw`$$
\begin{flalign}
a &= b
\end{flalign}
$$`,
   String.raw`$$
\begin{subequations}
\begin{align}
a &= b
\end{align}
\end{subequations}
$$`,
  ];
  for (const input of cases) {
   const doc=render(input);
   expect(doc.querySelector('.math-block'), input).not.toBeNull();
   expect(doc.querySelector('.katex-display'), input).not.toBeNull();
   expect(doc.querySelector('.katex-error'), input).toBeNull();
  }
 });

 it('keeps MathML semantics/annotation intact through DOMPurify and excludes formulas from search highlighting', () => {
  const doc=render('Ratio $\\frac{a}{b}$ with frac text.');
  expect(doc.querySelector('math semantics annotation[encoding="application/x-tex"]')?.textContent).toBe('\\frac{a}{b}');
  const count=highlightDocument(doc,['frac','a']);
  expect(count).toBe(2); // "a" in Ratio and "frac" in prose only
  expect(doc.querySelector('.math-inline mark')).toBeNull();
  expect(doc.querySelector('math mark')).toBeNull();
 });

 it('renders multiple \\tag equations, consecutive OCR duplicate tags, tagged aligned/gathered, inline tags, truncated MinerU \\tag{\\(…\\}, and HTML entities cleanly', () => {
  const multiTag=String.raw`\[
RR=\frac{x_f}{x_i}=-T=-A_{OL}\beta \tag{31.100},\qquad RR=-\frac{v_r}{v_t} \tag{31.101}
\]`;
  const multiDoc=render(multiTag);
  expect(multiDoc.querySelector('.katex-error')).toBeNull();
  expect(multiDoc.querySelector('.katex-display')).not.toBeNull();
  expect(multiDoc.querySelector('.math-block')?.textContent).toContain('31.100');
  expect(multiDoc.querySelector('.math-block')?.textContent).toContain('31.101');
  // Original TeX is preserved on data-tex.
  expect(multiDoc.querySelector('.math-block')?.getAttribute('data-tex')).toBe(
   String.raw`RR=\frac{x_f}{x_i}=-T=-A_{OL}\beta \tag{31.100},\qquad RR=-\frac{v_r}{v_t} \tag{31.101}`
  );

  // Consecutive MinerU duplicate/partial tags collapse to the final full tag.
  for (const input of [
   String.raw`$$g_m r_o = \frac{2}{\lambda (V_{GS}-V_{THN})} \tag {9.61}\tag{9.61}$$`,
   String.raw`$$\begin{array}{l} v_{avg+} = 2 v_{in+} - V_{CI+} \end{array} \tag {30}\tag{30.84}$$`,
   String.raw`$$\begin{array}{l} 20\mathrm{Log}|A_{OL}\beta| = 20\mathrm{Log}(A_o) \end{array} \tag {3}\tag{31.97}$$`,
  ]) {
   const doc=render(input);
   expect(doc.querySelector('.katex-error'), input).toBeNull();
   expect(doc.querySelector('.katex-display'), input).not.toBeNull();
  }
  const collapsed=render(String.raw`$$x = 1 \tag {30}\tag{30.84}$$`);
  expect(collapsed.querySelector('.katex-html')?.textContent).toContain('(30.84)');
  expect(collapsed.querySelector('.katex-html')?.textContent).not.toContain('(30)');

  // Outer aligned/gathered containing \tag promotes cleanly to align*/gather*.
  const alignedTagged=render(String.raw`$$
\begin{aligned}
a &= 1 \tag{1} \\
b &= 2 \tag{2}
\end{aligned}
$$`);
  expect(alignedTagged.querySelector('.katex-error')).toBeNull();
  expect(alignedTagged.querySelector('.katex-html')?.textContent).toContain('(1)');
  expect(alignedTagged.querySelector('.katex-html')?.textContent).toContain('(2)');

  // Inline \tag degrades cleanly without KaTeX error.
  const inlineTagged=render(String.raw`Recall \(x = 1 \tag{1}\) and $y = 2 \tag*{*}$ here.`);
  expect(inlineTagged.querySelector('.katex-error')).toBeNull();
  expect(inlineTagged.querySelectorAll('.math-inline')).toHaveLength(2);

  // Truncated MinerU symbolic tag `\tag{\( (*) \}` repairs cleanly.
  const mineruSym=render(String.raw`$$g H = H g, \quad \text{for all } g \in G.\tag{\( (*) \}$$`);
  expect(mineruSym.querySelector('.katex-error')).toBeNull();
  expect(mineruSym.querySelector('.katex-display')).not.toBeNull();

  // HTML entities inside OCR'd formulas decode cleanly before KaTeX parsing.
  const entities=render(String.raw`$\mathrm{V_{OUT}} = \frac{\mathrm{DACR &lt; 4:0 &gt;}}{2^5}$`);
  expect(entities.querySelector('.katex-error')).toBeNull();
  expect(entities.querySelector('.katex-html')?.textContent).toContain('<');
  expect(entities.querySelector('.katex-html')?.textContent).toContain('>');

  // Multiple \tag inside an outer equation environment also promote cleanly.
  const eqMulti=render(String.raw`$$
\begin{equation}
a = 1 \tag{1},\qquad b = 2 \tag{2}
\end{equation}
$$`);
  expect(eqMulti.querySelector('.katex-error')).toBeNull();
  expect(eqMulti.querySelector('.katex-html')?.textContent).toContain('(1)');
  expect(eqMulti.querySelector('.katex-html')?.textContent).toContain('(2)');
 });

 it('renders inline math inside raw HTML tables while keeping currency literal and sanitizing HTML', () => {
  const htmlTable='<table><tr><td colspan="2">Bias current, $I_D$ and $V_{DS,sat}$</td><td onclick="alert(1)">$\\overline{POR}$<script>alert(1)</script></td><td>$5</td><td>$10</td></tr></table>';
  const doc=render(htmlTable);
  expect(doc.querySelector('table')).not.toBeNull();
  expect(doc.querySelector('td[colspan="2"]')).not.toBeNull();
  expect(doc.querySelector('script,[onclick]')).toBeNull();
  expect(doc.querySelector('.katex-error')).toBeNull();
  expect([...doc.querySelectorAll('table .math-inline')].map(el=>el.getAttribute('data-tex'))).toEqual([
   'I_D',
   'V_{DS,sat}',
   '\\overline{POR}',
  ]);
  const cells=[...doc.querySelectorAll('table td')].map(el=>el.textContent?.trim());
  expect(cells.slice(-2)).toEqual(['$5','$10']);
 });
});
