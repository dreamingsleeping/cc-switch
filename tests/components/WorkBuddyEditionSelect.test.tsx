import {afterEach,expect,it,vi} from 'vitest';
import {cleanup,fireEvent,render,screen,waitFor} from '@testing-library/react';
import {QueryClient,QueryClientProvider} from '@tanstack/react-query';
import {WorkBuddyEditionSelect} from '@/components/providers/WorkBuddyEditionSelect';
const api=vi.hoisted(()=>({get:vi.fn(),save:vi.fn()}));
vi.mock('@/lib/api/settings',()=>({settingsApi:api}));
afterEach(cleanup);
it('使用原应用设置切到国际版，不覆盖其它应用设置或触碰登录凭据',async()=>{
 const settings={workbuddyEdition:'cn',language:'zh',autoLaunch:true};
 api.get.mockResolvedValue(settings);api.save.mockResolvedValue(true);
 const client=new QueryClient({defaultOptions:{queries:{retry:false}}});
 render(<QueryClientProvider client={client}><WorkBuddyEditionSelect /></QueryClientProvider>);
 const select=await screen.findByLabelText('WorkBuddy 登录版本');
 await waitFor(()=>expect(select).toBeEnabled());
 fireEvent.change(select,{target:{value:'global'}});
 await waitFor(()=>expect(api.save).toHaveBeenCalledWith({...settings,workbuddyEdition:'global'}));
 await waitFor(()=>expect(select).toHaveValue('global'));
});
