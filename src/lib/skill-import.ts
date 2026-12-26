import {parseDocument} from 'yaml';
import type {CustomSkill} from './types';

export async function importSkill(files:File[],folder:boolean):Promise<CustomSkill>{
 const entries=files.map(file=>({file,path:folder?file.webkitRelativePath.split('/').slice(1).join('/'):file.name}));
 const main=entries.find(({path})=>path.toLowerCase()==='skill.md');
 if(!main)throw new Error('请选择 SKILL.md 或根目录包含该文件的技能文件夹');
 const references=folder?entries.filter(({path})=>/^(references|assets)\//.test(path)&&/\.(mdx?|txt|json|ya?ml|csv|tsv)$/i.test(path)
  &&path.split('/').every(part=>part&&!part.startsWith('.'))):[];
 if(main.file.size+references.reduce((n,entry)=>n+entry.file.size,0)>8*1024*1024)throw new Error('每个技能的文字资料不能超过 8 MB');
 const text=(await main.file.text()).replace(/^\uFEFF/,'').replace(/\r\n?/g,'\n');
 const match=/^---[ \t]*\n([\s\S]*?)\n---[ \t]*\n([\s\S]+)$/.exec(text);
 if(!match?.[2].trim())throw new Error('SKILL.md 需要包含名称、描述和正文');
 const header=parseDocument(match[1],{schema:'core'});
 if(header.errors.length)throw new Error('SKILL.md 文件头格式错误');
 const name=header.get('name'),description=header.get('description');
 if(typeof name!=='string'||name.length>64||!/^[a-z0-9]+(-[a-z0-9]+)*$/.test(name))
  throw new Error('name 请使用小写字母、数字和连字符，最多 64 个字符');
 if(typeof description!=='string'||!description.trim()||[...description.trim()].length>1024)
  throw new Error('请填写 description，最多 1024 个字符');
 const content:Record<string,string>={'SKILL.md':match[2].trim()};
 for(const {file,path} of references)content[path]=await file.text();
 return {name,description:description.trim(),files:content};
}
