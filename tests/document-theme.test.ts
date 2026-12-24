// @vitest-environment happy-dom
import {expect,it} from 'vitest';
import {builtins,compileTheme,loadTheme,themeOptions,themeSelector,saveDocumentTheme,currentTheme,themeKey} from '../src/lib/document-theme';

it('maps Typora content selectors without matching surrounding controls',()=>{
 expect(themeSelector('body #write > h2','.doc')).toBe('.doc > h2');
 expect(themeSelector('#write .md-fences','.doc')).toBe('.doc pre');
 expect(themeSelector('table tr:nth-child(2n)','.doc')).toBe('.doc table tr:nth-child(2n)');
 for(const unsafe of ['#write + div','#write ~ p','.sidebar','html .settings-window','body:has(p)','*']){
  expect(themeSelector(unsafe,'.doc')).toBe('');
 }
});

it('keeps preview styles separate from saved reader and editor styles',()=>{
 const source='#write h2{color:green;position:fixed} .sidebar{color:red} body{background-image:url("https://example.org/bg.jpg")}';
 const preview=compileTheme(source,true);
 expect(preview).toContain('.theme-sample h2');
 expect(preview).not.toMatch(/#rich-editor|\.sidebar|position:|example\.org/);
 const applied=compileTheme(source);
 expect(applied).toContain('#rich-editor .tiptap');
 expect(applied).toContain('.search-preview-body.tiptap');
 expect(applied).not.toContain('.theme-sample');
});

it('loads every preset offline and leaves the default document untouched',async()=>{
 for(const name of Object.keys(builtins)){
  const {css,missing}=await loadTheme(name);
  expect(missing).toBe(0);
  if(name==='default')expect(compileTheme(css)).toBe('');
  else expect(compileTheme(css,true),name).toContain('blockquote');
 }
});

it('indents Chinese body paragraphs and leaves list items and table cells flush',()=>{
 for(const name of ['thesis','notice','letterhead']){
  const css=compileTheme(builtins[name],true);
  expect(css).toMatch(/theme-sample p\{[^}]*text-indent:2em/);
  for(const tag of ['li','td','th','blockquote'])expect(css).toContain('theme-sample '+tag+' p{text-indent:0');
 }
});

it('reserves the red heading for letterhead and aligns notice signatures on the right',()=>{
 for(const name of ['notice','letterhead']){
  const css=compileTheme(builtins[name],true);
  expect(css).toMatch(/theme-sample blockquote\{[^}]*text-align:right/);
  expect(css.includes('#b21d21')).toBe(name==='letterhead');
 }
});

it('keeps the last reading style if a theme has no usable rules',()=>{
 const original=currentTheme();
 const selected={...original,name:'forest'};
 try{
  saveDocumentTheme(selected,builtins.forest);
  expect(currentTheme()).toEqual(selected);
  expect(()=>saveDocumentTheme({...selected,name:'empty.css'},'.sidebar{color:red}')).toThrow('没有可用的正文样式');
  expect(currentTheme()).toEqual(selected);
 }finally{
  saveDocumentTheme(original,builtins.default);
  localStorage.removeItem(themeKey);
 }
});

it.each(['AMatriz','GitHub'])('offers %s offline in both the theme sample and document',async name=>{
 expect(themeOptions(label=>label,[]).filter(item=>item.value===name)).toEqual([{value:name,label:name}]);
 const {css}=await loadTheme(name);
 expect(css).not.toMatch(/@import|url\(/);
 for(const preview of [true,false]){
  const styles=compileTheme(css,preview);
  expect(styles).toContain(preview?'.theme-sample h2':'#rich-editor .tiptap');
  expect(styles).toContain('tr:nth-child(even) td');
  expect(styles).toContain('pre code');
 }
});
