import { useEffect, type ReactNode } from 'react';
import { App as AntdApp, ConfigProvider } from 'antd';
import zhCN from 'antd/locale/zh_CN';
import { registerNotify, unregisterNotify } from './notify';

/** 把 antd App 上下文里的 message/modal 实例注册到 notify，供非组件模块调用。 */
function Bridge() {
  const { message, modal } = AntdApp.useApp();
  useEffect(() => {
    registerNotify({
      toast: (msg) => { message.open({ content: msg, type: 'info' }); },
      confirm: (title, text, onOk, okLabel) => {
        modal.confirm({ title, content: text, okText: okLabel, cancelText: '取消', onOk });
      },
    });
    return () => unregisterNotify();
  }, [message, modal]);
  return null;
}

/** 管理端根节点：中文语言包 + antd App 上下文，主题保持 antd 默认。 */
export function AntdRoot({ children }: { children: ReactNode }) {
  return (
    <ConfigProvider locale={zhCN}>
      <AntdApp>
        <Bridge />
        {children}
      </AntdApp>
    </ConfigProvider>
  );
}

export { confirmDialog, toast } from './notify';
