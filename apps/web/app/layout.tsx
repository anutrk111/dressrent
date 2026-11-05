import type { ReactNode } from 'react';
export default function Layout({children}: {children: ReactNode}) {
  return <html lang="en"><body style={{fontFamily:'sans-serif',margin:'3rem',color:'#18332f'}}>{children}</body></html>;
}
