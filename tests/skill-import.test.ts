// @vitest-environment happy-dom
import {expect,it} from 'vitest';
import {importSkill} from '../src/lib/skill-import';
it('只导入 SKILL.md，支持换行、YAML 描述和其他字段',async()=>{
 const file=new File(['\uFEFF---\r\nname: weekly-report\r\ndescription: >-\r\n  汇总进度\r\n  和风险\r\nallowed-tools: bash\r\n---\r\n整理周报。'],'SKILL.md');
 expect(await importSkill([file],false)).toEqual({name:'weekly-report',description:'汇总进度 和风险',files:{'SKILL.md':'整理周报。'}});
});
it.each(['普通正文','---\nname: bad name\ndescription: desc\n---\n示例','---\nname: a\n---\n无描述','---\nname: a\ndescription: d\n---\n','---\nname: bot\nname: two\ndescription: d\n---\n正文'])('拒绝无效技能 %s',async text=>{
 await expect(importSkill([new File([text],'SKILL.md')],false)).rejects.toThrow();
});
it('不自动选择子目录的技能',async()=>{
 const file=Object.defineProperty(new File(['ignored'],'SKILL.md'),'webkitRelativePath',{value:'root/sub/SKILL.md'});
 await expect(importSkill([file],true)).rejects.toThrow('请选择 SKILL.md');
});
