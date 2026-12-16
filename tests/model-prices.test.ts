// @vitest-environment happy-dom
import {afterEach,expect,it,vi} from 'vitest';
import {dollars,requestCost,trialCost} from '../src/lib/model-prices';

const prices={
 'demo':{input_cost_per_token:1e-6,output_cost_per_token:2e-6,
  input_cost_per_token_above_128k_tokens:2e-6,output_cost_per_token_above_128k_tokens:3e-6},
 'demo-latest':{alias_of:'demo'}
};

it('uses input and output rates including aliases and tiers per request',()=>{
 expect(requestCost(prices,'demo-latest',128000,500)).toBeCloseTo(.129,8);
 expect(requestCost(prices,'demo',128001,500)).toBeCloseTo(.257502,8);
 expect(dollars(.0000064)).toBe('$0.000006');
 expect(dollars(.00000001)).toBe('< $0.000001');
});
it('skips missing, broken and unpriced models',()=>{
 for(const row of [{},{alias_of:'unknown'},{alias_of:'bad'},{input_cost_per_token:1},
  {input_cost_per_token:0,output_cost_per_token:0},{input_cost_per_token:-1,output_cost_per_token:2}]){
  expect(requestCost({bad:row},'bad',500,200)).toBeNull();
 }
 expect(requestCost(prices,'custom',500,200)).toBeNull();
});
it('charges one draft or one pass per batch plus summary input and final writing',()=>{
 const single={model:'demo',count:2,input_tokens:80000,request_inputs:[80000],batches:1,output_tokens:1000};
 expect(trialCost(prices,single)).toBeCloseTo(.082,8);
 const batch={...single,batches:2,input_tokens:160200,request_inputs:[80000,80000,200]};
 expect(trialCost(prices,batch)).toBeCloseTo(.1682,8);
 expect(trialCost({},batch)).toBeNull();
});
const hour=3600000;
const key='sag.model-prices';
const updated={demo:{input_cost_per_token:2e-6,output_cost_per_token:3e-6}};
afterEach(()=>{
 localStorage.removeItem(key);
 vi.useRealTimers();
 vi.unstubAllGlobals();
 vi.restoreAllMocks();
});

it('does not read, fetch or write before opt-in and shares one hourly refresh',async()=>{
 vi.useFakeTimers();
 const fetcher=vi.fn().mockResolvedValueOnce(Response.json(prices)).mockResolvedValueOnce(Response.json(updated));
 vi.stubGlobal('fetch',fetcher);
 vi.resetModules();
 const {modelPrices}=await import('../src/lib/model-prices');
 await vi.advanceTimersByTimeAsync(hour);
 expect(fetcher).not.toHaveBeenCalled();
 expect(localStorage.getItem(key)).toBeNull();
 const a=vi.fn(),b=vi.fn();
 const stopA=modelPrices.subscribe(a),stopB=modelPrices.subscribe(b);
 await vi.advanceTimersByTimeAsync(0);
 expect(fetcher).toHaveBeenCalledTimes(1);
 expect(fetcher).toHaveBeenCalledWith('https://sag.wiki/model_prices_and_context_window.json',
  expect.objectContaining({credentials:'omit',referrerPolicy:'no-referrer'}));
 expect(a).toHaveBeenLastCalledWith(prices);
 expect(b).toHaveBeenLastCalledWith(prices);
 stopB();
 await vi.advanceTimersByTimeAsync(hour-1);
 expect(fetcher).toHaveBeenCalledTimes(1);
 await vi.advanceTimersByTimeAsync(1);
 expect(a).toHaveBeenLastCalledWith(updated);
 expect(JSON.parse(localStorage.getItem(key)!)).toEqual({prices:updated,updatedAt:Date.now()});
 stopA();
 await vi.advanceTimersByTimeAsync(hour*2);
 expect(fetcher).toHaveBeenCalledTimes(2);
});

it('reuses the disk cache across restarts, keeps it on failed updates and recovers',async()=>{
 vi.useFakeTimers();
 const previous=JSON.stringify({updatedAt:Date.now()-hour/2,prices});
 localStorage.setItem(key,previous);
 const fetcher=vi.fn().mockRejectedValueOnce(new TypeError('offline'))
  .mockResolvedValueOnce(Response.json({})).mockResolvedValueOnce(Response.json(updated));
 vi.stubGlobal('fetch',fetcher);
 const warn=vi.spyOn(console,'warn').mockImplementation(()=>{});
 vi.resetModules();
 const {modelPrices}=await import('../src/lib/model-prices');
 const onChange=vi.fn();
 const stop=modelPrices.subscribe(onChange);
 expect(onChange).toHaveBeenLastCalledWith(prices);
 await vi.advanceTimersByTimeAsync(hour/2-1);
 expect(fetcher).not.toHaveBeenCalled();
 await vi.advanceTimersByTimeAsync(1);
 expect(fetcher).toHaveBeenCalledTimes(1);
 await vi.advanceTimersByTimeAsync(hour);
 expect(warn).toHaveBeenCalledTimes(2);
 expect(localStorage.getItem(key)).toBe(previous);
 expect(onChange).toHaveBeenLastCalledWith(prices);
 await vi.advanceTimersByTimeAsync(hour);
 expect(onChange).toHaveBeenLastCalledWith(updated);
 stop();
});

it('shows stale prices immediately and aborts in-flight requests when disabled',async()=>{
 vi.useFakeTimers();
 const previous=JSON.stringify({updatedAt:Date.now()-2*hour,prices});
 localStorage.setItem(key,previous);
 let complete!:(response:Response)=>void;
 const fetcher=vi.fn(()=>new Promise<Response>(resolve=>complete=resolve));
 vi.stubGlobal('fetch',fetcher);
 vi.resetModules();
 const {modelPrices}=await import('../src/lib/model-prices');
 const onChange=vi.fn();
 const stop=modelPrices.subscribe(onChange);
 expect(onChange).toHaveBeenLastCalledWith(prices);
 expect(fetcher).toHaveBeenCalledTimes(1);
 stop();
 expect(vi.mocked(fetch).mock.calls[0][1]?.signal?.aborted).toBe(true);
 complete(Response.json(updated));
 await vi.advanceTimersByTimeAsync(hour*2);
 expect(fetcher).toHaveBeenCalledTimes(1);
 expect(localStorage.getItem(key)).toBe(previous);
});
