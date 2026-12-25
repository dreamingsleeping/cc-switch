import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {useState} from 'react';
import {cleanup,fireEvent,render,screen,waitFor} from '@testing-library/react';
import {QueryClient,QueryClientProvider} from '@tanstack/react-query';
import {CodeBuddySdkAuthSection} from '@/components/providers/forms/CodeBuddySdkAuthSection';
const api=vi.hoisted(()=>({listAccounts:vi.fn(),listModels:vi.fn(),startLogin:vi.fn(),pollLogin:vi.fn(),cancelLogin:vi.fn(),removeAccount:vi.fn(),restartGateway:vi.fn(),openExternal:vi.fn()}));
vi.mock('@/lib/api',()=>({codeBuddySdkApi:api,settingsApi:{openExternal:api.openExternal}}));
const cn={id:'cb-cn-'+'1'.repeat(32),region:'cn',userId:'same-user',userName:'国内账号',userNickname:'',authenticatedAt:1700000000,regionVerified:true,sdkReady:true,source:'sdk'};
const global={...cn,id:'cb-global-'+'1'.repeat(32),region:'global',userName:'国际账号'};
beforeEach(()=>{Object.values(api).forEach(fn=>fn.mockReset());api.listAccounts.mockResolvedValue([cn,global]);api.listModels.mockResolvedValue([{id:'fixture'}]);api.startLogin.mockResolvedValue('official-flow');api.cancelLogin.mockResolvedValue(undefined);api.restartGateway.mockResolvedValue(undefined);api.openExternal.mockResolvedValue(undefined);});
afterEach(cleanup);
function mount(select=vi.fn(), fixedRegion?: "cn" | "global"){
 const client=new QueryClient({defaultOptions:{queries:{retry:false},mutations:{retry:false}}});
 function Form() {
  const [accountId, setAccountId] = useState<string | null>(null);
  return <CodeBuddySdkAuthSection mode="select" fixedRegion={fixedRegion} selectedAccountId={accountId}
   onAccountSelect={id => { setAccountId(id); select(id); }}/>
 }
 render(<QueryClientProvider client={client}><Form/></QueryClientProvider>);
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

it('国际入口隐藏旧版未核实地区的SDK登记及国内账号，不清除原记录', async () => {
 api.listAccounts.mockResolvedValue([cn,{...global,regionVerified:false,sdkReady:false}]);
 mount(vi.fn(),'global');
 await waitFor(()=>expect(api.listAccounts).toHaveBeenCalled());
 expect(screen.queryByRole('option',{name:/国内账号|国际账号/})).toBeNull();
 expect(api.removeAccount).not.toHaveBeenCalled();
});

it('国内旧 SDK 登记提示重新授权，授权完成后只加载国内账号目录', async () => {
 const legacy = {...cn,regionVerified:false,sdkReady:false};
 api.listAccounts.mockResolvedValueOnce([legacy,global]).mockResolvedValue([cn,global]);
 api.pollLogin.mockResolvedValue({complete:true,accountId:cn.id});
 const select=mount(vi.fn(),'cn');
 expect(await screen.findByText(/检测到旧的国内 SDK 账号登记/)).toBeInTheDocument();
 expect(screen.queryByRole('option',{name:/国内账号|国际账号/})).toBeNull();
 fireEvent.click(screen.getByRole('button',{name:'使用官方 SDK 登录'}));
 await waitFor(()=>expect(api.startLogin).toHaveBeenCalledWith('cn'));
 await waitFor(()=>expect(select).toHaveBeenCalledWith(cn.id));
 expect(select).not.toHaveBeenCalledWith(global.id);
 fireEvent.click(await screen.findByRole('button',{name:'加载账号（重启网关）'}));
 await waitFor(()=>expect(api.listModels).toHaveBeenCalledWith(cn.id));
 expect(api.listModels).not.toHaveBeenCalledWith(global.id);
});

it('授权中心已收录的WorkBuddy账号直接显示，尚无SDK授权时不绑定网关', async () => {
 const other={...cn,id:'cb-cn-'+'2'.repeat(32),userId:'other-user',userName:'另一个WorkBuddy账号',source:'workbuddy',regionVerified:false,sdkReady:false};
 api.listAccounts.mockResolvedValue([cn,other,global]);
 const select=mount(vi.fn(),'cn');
 const row=await screen.findByRole('option',{name:/另一个WorkBuddy账号/});
 expect(row).toHaveValue(other.id);
 fireEvent.change(screen.getByLabelText('选择 SDK 账号'),{target:{value:other.id}});
 expect(select).toHaveBeenLastCalledWith(null);
 expect(screen.getByText(/无需在 WorkBuddy 页面点击添加/)).toBeInTheDocument();
 expect(api.restartGateway).not.toHaveBeenCalled();
});

it('国际授权网址可见，自动打开失败仍保留官方地址和复制入口', async () => {
 const authUrl='https://www.codebuddy.ai/fixture-signin';
 api.pollLogin.mockResolvedValue({authUrl,complete:false});
 api.openExternal.mockRejectedValue(new Error('fixture browser failure'));
 mount(vi.fn(),'global');
 fireEvent.click(await screen.findByRole('button',{name:'添加账号或重新登录'}));
 expect(await screen.findByRole('link',{name:authUrl})).toHaveAttribute('href',authUrl);
 expect(await screen.findByText(/浏览器未能自动打开/)).toBeInTheDocument();
 expect(screen.getByRole('button',{name:'复制登录链接'})).toBeEnabled();
});

it('选择已授权账号会核对其模型目录，已经加载的账号不重启网关', async () => {
 const select=mount(vi.fn(),'global');
 await screen.findByRole('option',{name:/国际.*国际账号/});
 fireEvent.change(screen.getByLabelText('选择 SDK 账号'),{target:{value:global.id}});
 await waitFor(() => expect(api.listModels).toHaveBeenCalledWith(global.id));
 expect(api.restartGateway).not.toHaveBeenCalled();
 expect(select).toHaveBeenCalledWith(global.id);
});

it('未加载的已授权账号只重启一次，随后核对同一账号的目录', async () => {
 api.listModels.mockRejectedValueOnce('HTTP 404: QODER_SDK_GATEWAY_ACCOUNT_UNAVAILABLE');
 mount(vi.fn(), 'global');
 await screen.findByRole('option', {name: /国际.*国际账号/});
 fireEvent.change(screen.getByLabelText('选择 SDK 账号'), {target: {value: global.id}});
 await waitFor(()=>expect(api.restartGateway).toHaveBeenCalledTimes(1));
 await waitFor(() => expect(api.listModels.mock.calls).toEqual([[global.id], [global.id]]));
});

it('所选国际账号授权失效时保留错误，不重启网关或改选国内账号', async () => {
 api.listModels.mockRejectedValueOnce('HTTP 401: CODEBUDDY_AUTH_REQUIRED');
 const select = mount(vi.fn(), 'global');
 await screen.findByRole('option', {name: /国际.*国际账号/});
 fireEvent.change(screen.getByLabelText('选择 SDK 账号'), {target: {value: global.id}});
 await waitFor(() => expect(api.listModels).toHaveBeenCalledWith(global.id));
 await waitFor(() => expect(screen.getByLabelText('选择 SDK 账号')).toBeEnabled());
 expect(api.restartGateway).not.toHaveBeenCalled();
 expect(select.mock.calls).toEqual([[global.id]]);
});
