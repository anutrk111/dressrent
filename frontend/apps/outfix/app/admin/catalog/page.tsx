'use client';
import { useEffect, useState } from 'react';
import { adminApi, imgUrl, type AdminProduct } from '../../../lib/api';
import { inr } from '../../../lib/format';
import Link from 'next/link';

export default function AdminCatalog() {
  const [products, setProducts] = useState<AdminProduct[]>([]);
  const [err, setErr] = useState('');
  useEffect(() => {
    adminApi.products().then(r => setProducts(r.products)).catch(e => setErr(e.message));
  }, []);
  return (
    <>
      <div className="console-top"><h1>Catalog</h1><span><Link className="btn sm" href="/admin/catalog/new">+ New product</Link>{' '}<button className="chip" onClick={() => adminApi.products().then(r => setProducts(r.products)).catch(e => setErr(e.message))}>Refresh</button></span></div>
      {err && <p className="error">{err}</p>}
      <table className="data">
        <thead><tr><th>Product</th><th>Category</th><th>4-day rent</th><th>8-day rent</th><th>Deposit</th><th>Status</th></tr></thead>
        <tbody>
          {products.map(p => (
            <tr key={p.id}>
              <td><div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
                {p.thumb && <img src={imgUrl(p.thumb)} alt="" style={{ width: 40, height: 52, objectFit: 'cover' }} />}
                <div><strong>{p.name}</strong><br /><span className="muted">{p.sku_code}</span></div>
              </div></td>
              <td>{p.category}</td>
              <td>{inr(p.rental_4day_paise)}</td><td>{inr(p.rental_8day_paise)}</td>
              <td>{inr(p.deposit_paise)}</td>
              <td><span className="status">{p.status}</span><br /><Link href={`/admin/catalog/${p.id}`} style={{ fontSize: 11 }}>Edit</Link></td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}
