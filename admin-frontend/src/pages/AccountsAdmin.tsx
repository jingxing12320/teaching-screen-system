import { useEffect, useState } from 'react'
import { Card, Form, Input, Button, message, Table } from 'antd'
import { http } from '../api/http'
import type { CreateStudentRequest } from '../../../shared/contracts/CreateStudentRequest'
export default function AccountsAdmin() {
  const [form]=Form.useForm()
  const [audit,setAudit]=useState<Record<string,unknown>[]>([])
  const [busy,setBusy]=useState(false)
  const load=()=>http.get('/auth/audit').then(({data})=>setAudit(data)).catch(()=>message.error('读取操作记录失败'))
  useEffect(()=>{void load()},[])
  return <>
    <Card title="创建学生账号">
      <Form form={form} layout="vertical" style={{maxWidth:480}} onFinish={async(body:CreateStudentRequest)=>{
        setBusy(true)
        try{await http.post('/auth/students',body);message.success('学生账号已创建');form.resetFields();void load()}
        catch(e:any){message.error(e.response?.data?.message||'创建失败')}
        finally{setBusy(false)}
      }}>
        <Form.Item label="学号" name="studentId" rules={[{required:true}]}><Input /></Form.Item>
        <Form.Item label="姓名" name="name" rules={[{required:true}]}><Input /></Form.Item>
        <Form.Item label="初始密码（至少 12 个字符）" name="password" rules={[{required:true,min:12}]}><Input.Password autoComplete="new-password" /></Form.Item>
        <Button htmlType="submit" type="primary" loading={busy}>创建账号</Button>
      </Form>
    </Card>
    <Card title="最近 200 条操作记录" extra={<Button onClick={load}>刷新</Button>}>
      <Table rowKey="id" dataSource={audit} columns={[
        {title:'时间',dataIndex:'created_at'},{title:'操作人',dataIndex:'actor'},
        {title:'操作',dataIndex:'action'},{title:'详情',dataIndex:'details'},
      ]} />
    </Card>
  </>
}
