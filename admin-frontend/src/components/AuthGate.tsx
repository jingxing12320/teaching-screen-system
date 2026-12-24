import { useEffect, useState, type ReactNode } from 'react'
import { Button, Card, Form, Input, Alert, Spin, Modal, message } from 'antd'
import { http } from '../api/http'
import type { Identity } from '../../../shared/contracts/Identity'
import type { LoginRequest } from '../../../shared/contracts/LoginRequest'
import type { ChangePasswordRequest } from '../../../shared/contracts/ChangePasswordRequest'

export default function AuthGate({ children }: { children: ReactNode }) {
  const [user, setUser] = useState<Identity | null>(null)
  const [checking, setChecking] = useState(true)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [passwordOpen, setPasswordOpen] = useState(false)
  useEffect(() => {
    let active = true
    http.get<Identity>('/auth/me').then(({ data }) => { if (active && data.role === 'admin') setUser(data) })
      .catch(() => {}).finally(() => { if (active) setChecking(false) })
    const expired = () => setUser(null)
    window.addEventListener('session-expired', expired)
    return () => { active = false; window.removeEventListener('session-expired', expired) }
  }, [])
  const login = async (body: LoginRequest) => {
    setBusy(true); setError('')
    try { const { data } = await http.post('/auth/login', body); setUser(data.data.user) }
    catch (e: any) { setError(e.response?.data?.message || '无法连接后端，请重试') }
    finally { setBusy(false) }
  }
  if (checking) return <Spin fullscreen tip="正在检查登录状态" />
  if (!user) return <div style={{ display: 'grid', placeItems: 'center', minHeight: '100vh' }}><Card title="管理员登录" style={{ width: 380 }}>
    <Form layout="vertical" onFinish={login} initialValues={{ username: 'admin' }}>
      <Form.Item label="账号" name="username" rules={[{ required: true }]}><Input autoComplete="username" /></Form.Item>
      <Form.Item label="密码" name="password" rules={[{ required: true }]}><Input.Password autoComplete="current-password" /></Form.Item>
      {error && <Alert type="error" message={error} style={{ marginBottom: 16 }} />}
      <Button htmlType="submit" type="primary" block loading={busy}>登录</Button>
    </Form>
  </Card></div>
  return <>
    <div style={{ textAlign: 'right', padding: '4px 16px' }}>
      {user.name} <Button type="link" onClick={() => setPasswordOpen(true)}>修改密码</Button>
      <Button onClick={async () => { await http.post('/auth/logout'); setUser(null) }}>退出登录</Button>
    </div>
    {children}
    <Modal title="修改密码" open={passwordOpen} onCancel={() => setPasswordOpen(false)} footer={null} destroyOnClose>
      <Form layout="vertical" onFinish={async (body: ChangePasswordRequest) => {
        try { await http.post('/auth/password', body); setPasswordOpen(false); setUser(null); message.success('密码已更新，请重新登录') }
        catch (e: any) { message.error(e.response?.data?.message || '修改失败') }
      }}>
        <Form.Item label="原密码" name="currentPassword" rules={[{ required: true }]}><Input.Password autoComplete="current-password" /></Form.Item>
        <Form.Item label="新密码（至少 12 个字符）" name="newPassword" rules={[{ required: true, min: 12 }]}><Input.Password autoComplete="new-password" /></Form.Item>
        <Button htmlType="submit" type="primary">保存并重新登录</Button>
      </Form>
    </Modal>
  </>
}
