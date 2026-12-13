// @vitest-environment happy-dom
import {afterEach,describe,expect,it,vi} from 'vitest';
import {mount,tick,unmount} from 'svelte';
import RichEditor from '../src/components/RichEditor.svelte';

let app:ReturnType<typeof mount>|undefined;
afterEach(async()=>{
 if(app)await unmount(app);
 app=undefined;
 document.body.innerHTML='';
});

const mathDocument=`# Math Notes

Inline $V_{th} = V_{GS} - V_T$ and paren \\(E = mc^2\\) and number $-1$.

$$
\\frac{a}{b} = \\sqrt{x^2 + y^2}
$$

\\[
\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}
\\]
`;

describe('RichEditor math rendering and round-trip',()=>{
 it('renders inline and display math in read-only view mode without corrupting underscores or marking dirty',async()=>{
  const onChange=vi.fn();
  app=mount(RichEditor,{target:document.body,props:{editable:false,body:mathDocument,path:'/notes/math.md',onChange}});
  await tick();
  const inlines=document.querySelectorAll('#rich-editor .math-inline');
  const blocks=document.querySelectorAll('#rich-editor .math-block');
  expect(inlines).toHaveLength(3);
  expect(blocks).toHaveLength(2);
  expect([...inlines].map(el=>el.getAttribute('data-tex'))).toEqual(['V_{th} = V_{GS} - V_T','E = mc^2','-1']);
  expect([...blocks].map(el=>el.getAttribute('data-tex'))).toEqual([
   '\\frac{a}{b} = \\sqrt{x^2 + y^2}',
   '\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}',
  ]);
  expect(document.querySelectorAll('#rich-editor .katex')).toHaveLength(5);
  expect(document.querySelector('#rich-editor em')).toBeNull();
  expect(document.querySelector('#rich-editor .katex-error')).toBeNull();
  expect(onChange).not.toHaveBeenCalled();

  // Read-only mode must not open the TeX source editor on double-click.
  inlines[0].dispatchEvent(new MouseEvent('dblclick',{bubbles:true,cancelable:true}));
  await tick();
  expect(document.querySelector('.math-source-editor')).toBeNull();
 });

 it('round-trips math delimiters and allows editing a formula via double-click in editable mode',async()=>{
  const updates:string[]=[];
  app=mount(RichEditor,{target:document.body,props:{editable:true,body:mathDocument,path:'/notes/math.md',onChange:value=>updates.push(value)}});
  await tick();
  expect(updates).toHaveLength(0);

  const inline=document.querySelector<HTMLElement>('#rich-editor .math-inline')!;
  inline.dispatchEvent(new MouseEvent('dblclick',{bubbles:true,cancelable:true}));
  await tick();
  const input=document.querySelector<HTMLInputElement>('.math-source-inline');
  expect(input).not.toBeNull();
  expect(input!.value).toBe('V_{th} = V_{GS} - V_T');

  input!.value='x_1 + x_2 = 0';
  input!.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));
  await tick();

  expect(document.querySelector('.math-source-inline')).toBeNull();
  expect(updates.length).toBeGreaterThan(0);
  const latest=updates.at(-1)!;
  expect(latest).toContain('$x_1 + x_2 = 0$');
  expect(latest).toContain('\\(E = mc^2\\)');
  expect(latest).toContain('$-1$');
  expect(latest).toContain('$$\n\\frac{a}{b} = \\sqrt{x^2 + y^2}\n$$');
  expect(latest).toContain('\\[\n\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}\n\\]');
 });

 it('ignores IME Enter while composing and does not steal focus on blur',async()=>{
  const outside=document.createElement('button');
  outside.textContent='Outside';
  document.body.append(outside);
  const updates:string[]=[];
  app=mount(RichEditor,{target:document.body,props:{editable:true,body:'$x + 1$',path:'/notes/ime.md',onChange:value=>updates.push(value)}});
  await tick();

  const inline=document.querySelector<HTMLElement>('#rich-editor .math-inline')!;
  inline.dispatchEvent(new MouseEvent('dblclick',{bubbles:true,cancelable:true}));
  await tick();
  const input=document.querySelector<HTMLInputElement>('.math-source-inline')!;
  input.value='x + 2';
  input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true,cancelable:true}));
  await tick();
  // IME Enter must leave the editor open.
  expect(document.querySelector('.math-source-inline')).not.toBeNull();

  // Blurring to an outside control commits without yanking focus back.
  outside.focus();
  input.dispatchEvent(new FocusEvent('blur',{relatedTarget:outside}));
  await tick();
  expect(document.querySelector('.math-source-inline')).toBeNull();
  expect(document.activeElement).toBe(outside);
  expect(updates.at(-1)).toContain('$x + 2$');
 });
});
