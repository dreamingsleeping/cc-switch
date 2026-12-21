import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {cleanup,fireEvent,render,screen,waitFor} from '@testing-library/react';
import {QueryClient,QueryClientProvider} from '@tanstack/react-query';
import {CodeBuddySdkAuthSection} from '@/components/providers/forms/CodeBuddySdkAuthSection';
const api=vi.hoisted(()=>({listAccounts:vi.fn(),startLogin:vi.fn(),pollLogin:vi.fn(),cancelLogin:vi.fn(),removeAccount:vi.fn(),restartGateway:vi.fn(),openExternal:vi.fn()}));
vi.mock('@/lib/api',()=>({codeBuddySdkApi:api,settingsApi:{openExternal:api.openExternal}}));
const cn={id:'cb-cn-'+'1'.repeat(32),region:'cn',userId:'same-user',userName:'国内账号',userNickname:'',authenticatedAt:1700000000};
const global={...cn,id:'cb-global-'+'1'.repeat(32),region:'global',userName:'国际账号'};
beforeEach(()=>{Object.values(api).forEach(fn=>fn.mockReset());api.listAccounts.mockResolvedValue([cn,global]);api.startLogin.mockResolvedValue('official-flow');api.cancelLogin.mockResolvedValue(undefined);api.restartGateway.mockResolvedValue(undefined);api.openExternal.mockResolvedValue(undefined);});
afterEach(cleanup);
function mount(select=vi.fn(), fixedRegion?: "cn" | "global"){
 const client=new QueryClient({defaultOptions:{queries:{retry:false},mutations:{retry:false}}});
 render(<QueryClientProvider client={client}><CodeBuddySdkAuthSection mode="select" fixedRegion={fixedRegion} onAccountSelect={select}/></QueryClientProvider>);
 return select;
}
it('同一用户的国内国际账号分别绑定，国内入口打开官方网页，取消走原流程',async()=>{
 api.pollLogin.mockResolvedValue({authUrl:'https://www.codebuddy.cn/fixture-official-auth',complete:false});
 const select=mount();
 await screen.findByRole('option',{name:/国内.*国内账号/});
 fireEvent.change(screen.getByLabelText('选择 SDK 账号'),{target:{value:global.id}});
 expect(select).toHaveBeenCalledWith(global.id);
 fireEvent.click(screen.getByRole('button',{name:'添加账号或重新登录'}));
 await waitFor(()=>expect(api.startLogin).toHaveBeenCalledWith('cn'));
 await waitFor(()=>expect(api.openExternal).toHaveBeenCalledWith('https://www.codebuddy.cn/fixture-official-auth'));
 fireEvent.click(screen.getByRole('button',{name:'取消'}));
 await waitFor(()=>expect(api.cancelLogin).toHaveBeenCalledWith('official-flow'));
});
it('国际登录成功后回填该账号，不替换国内账号或把凭据交给前端',async()=>{
 api.pollLogin.mockResolvedValue({complete:true,accountId:global.id});
 const select=mount();
 await screen.findByLabelText('SDK 登录地区');
 fireEvent.change(screen.getByLabelText('SDK 登录地区'),{target:{value:'global'}});
 fireEvent.click(await screen.findByRole('button',{name:'添加账号或重新登录'}));
 await waitFor(()=>expect(api.startLogin).toHaveBeenCalledWith('global'));
 await waitFor(()=>expect(select).toHaveBeenCalledWith(global.id));
 expect(api.restartGateway).not.toHaveBeenCalled();
 expect(api.listAccounts).toHaveBeenCalled();
 expect(screen.getByRole('option',{name:/国内.*国内账号/})).toHaveValue(cn.id);
 fireEvent.click(screen.getByRole('button',{name:'加载账号（重启网关）'}));
 await waitFor(()=>expect(api.restartGateway).toHaveBeenCalledTimes(1));
});

it('国际预设固定走国际官方授权，只允许国际账号回填', async () => {
 const authUrl = 'https://www.codebuddy.ai/fixture-official-auth';
 api.pollLogin.mockResolvedValue({ authUrl, complete: true, accountId: global.id });
 const select = mount(vi.fn(), 'global');
 expect(await screen.findByRole('option', { name: /国际.*国际账号/ })).toHaveValue(global.id);
 expect(screen.queryByRole('option', { name: /国内.*国内账号/ })).toBeNull();
 expect(screen.getByLabelText('SDK 登录地区')).toBeDisabled();
 fireEvent.click(screen.getByRole('button', { name: '添加账号或重新登录' }));
 await waitFor(() => expect(api.startLogin).toHaveBeenCalledWith('global'));
 await waitFor(() => expect(api.openExternal).toHaveBeenCalledWith(authUrl));
 await waitFor(() => expect(select).toHaveBeenCalledWith(global.id));
 expect(select).not.toHaveBeenCalledWith(cn.id);
});
