import type { CSSProperties } from 'react';
import { ReadOutlined } from '@ant-design/icons';

/** 品牌图标：侧栏品牌区、登录页、初始化页共用，保证三处视觉一致。 */
export function BrandMark({ size = 28, iconSize = 15, radius = 8, style }: {
  /** 方块边长，侧栏 28、登录/初始化 52。 */
  size?: number;
  /** 图标字号，侧栏 15、登录/初始化 26。 */
  iconSize?: number;
  /** 方块圆角，侧栏 8、登录/初始化 15。 */
  radius?: number;
  style?: CSSProperties;
}) {
  return (
    <span
      aria-hidden
      style={{
        width: size, height: size, borderRadius: radius, background: 'var(--brand)', color: '#fff',
        display: 'grid', placeItems: 'center', fontSize: iconSize, flex: '0 0 auto', ...style,
      }}
    >
      <ReadOutlined />
    </span>
  );
}
