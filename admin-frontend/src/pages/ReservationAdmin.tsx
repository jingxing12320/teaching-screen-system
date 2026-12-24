import type { ResolveTieRequest } from '../../../shared/contracts/ResolveTieRequest'
import { apiFetch as fetch } from '../../../shared/request'
import React, { useState, useEffect } from 'react';
import { message, Card, Typography, Space, Tag, Button, Table, Form, Input, InputNumber, Select, Tabs, Popconfirm } from 'antd';
import { PlayCircleOutlined, SyncOutlined, StopOutlined, PlusOutlined, ReloadOutlined } from '@ant-design/icons';

const { Title, Text } = Typography;

export default function ReservationAdmin() {
  const [activityId, setActivityId] = useState<number| null>(null);
  const [currentStatus, setCurrentStatus] = useState<string>('ROUND1_VOTING');
  const [loading, setLoading] = useState(false);
  const [records, setRecords] = useState<any[]>([]);
  const [fetchingRecords, setFetchingRecords] = useState(false);
  // 👇 🌟 新增：用于存储第一轮实时票数的状态
  const [slotStats, setSlotStats] = useState<any[]>([]);
  const [fetchingStats, setFetchingStats] = useState(false);

  const [form] = Form.useForm();
  const [tieSlots,setTieSlots]=useState<number[]>([]);
  const [tieReason,setTieReason]=useState('');
  // 🌟 新增：给老师端用的时间段翻译机
  const formatTime = (rawStr: string) => {
    if (!rawStr) return '未知时间';
    const [day, period] = rawStr.split('-');
    const periodMap: Record<string, string> = {
      '1': '第1-2节',
      '2': '第3-4节',
      '3': '第5-6节',
      '4': '第7-8节'
    };
    return `${day} ${periodMap[period] || ''}`;
  };
  // 🌟 定义全量的 20 个时间段选项
  const ALL_SLOT_OPTIONS = ['周一', '周二', '周三', '周四', '周五'].flatMap(day => 
    [
      { label: '第1-2节', value: 1 },
      { label: '第3-4节', value: 2 },
      { label: '第5-6节', value: 3 },
      { label: '第7-8节', value: 4 }
    ].map(period => ({
      label: `${day} ${period.label}`,
      value: `${day}-${period.value}` 
    }))
  );
  // 提取出所有的 value 用于全选
  const ALL_SLOT_VALUES = ALL_SLOT_OPTIONS.map(opt => opt.value);

  const fetchCurrentActivityStats = async () => {
    setFetchingStats(true);
    try {
      const res = await fetch('/api/reservations/current');
      const json = await res.json();
      if (json.success && json.data.activity) {
        setActivityId(json.data.activity.id);
        setCurrentStatus(json.data.activity.status);
        // 关键：把带着 voteCount (票数) 的时间段数据存起来！
        setSlotStats(json.data.slots || []); 
      }
    } catch (error) {
      console.error('获取实时战况失败', error);
    } finally {
      setFetchingStats(false);
    }
  };

  // 网页刚打开时，自动去拉取一次数据
  useEffect(() => {
    fetchCurrentActivityStats();
  }, []);
  // --------------------------------------------------------
  // 🎯 核心功能 1：获取上岸名单
  // --------------------------------------------------------
  const fetchRecords = async () => {
    setFetchingRecords(true);
    try {
      const res = await fetch(`/api/reservations/${activityId}/records`);
      const json = await res.json();
      if (json.success) {
        setRecords(json.data);
      }
    } catch (error) {
      message.error('获取名单失败，请检查网络！');
    } finally {
      setFetchingRecords(false);
    }
  };
// 🌟 一键导出名单为 Excel (CSV)
  const exportToCSV = () => {
    if (records.length === 0) return alert('当前没有名单可以导出！');
    
    // 制作表头
    let csvContent = "data:text/csv;charset=utf-8,\uFEFF"; // 加上 BOM 头防止中文乱码
    csvContent += "学号,所选实验时间段,教室,选中方式,记录时间\n";
    
    // 填充数据
    records.forEach(r => {
      const row = [
        r.studentId,
        formatTime(r.timeSlot?.periodStr),
        '西116 实验室', // 如果有真实教室字段可以替换
        r.method === 'LOTTERY' ? '第一轮摇号中签' : '第二轮抢课捡漏',
        new Date(r.createdAt).toLocaleString()
      ];
      csvContent += row.join(",") + "\n";
    });

    // 触发下载
    const encodedUri = encodeURI(csvContent);
    const link = document.createElement("a");
    link.setAttribute("href", encodedUri);
    link.setAttribute("download", `排课上岸名单_${activityId}.csv`);
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
  };
  // 每次切换活动状态时，自动刷新名单
  useEffect(() => {
    if (activityId !== null) { // 👈 加上这句判断，防止报错
    fetchRecords();
    }
  }, [currentStatus, activityId]);

  // --------------------------------------------------------
  // 🎯 核心功能 2：摇号与结束活动
  // --------------------------------------------------------
  const handleSettleLottery = async () => {
    setLoading(true);
    const hide = message.loading('系统正在疯狂摇号中...', 0);
    try {
      const response = await fetch(`/api/reservations/${activityId}/settle`, { method: 'POST' });
      const res = await response.json();
      hide();
      if (res.success) {
        message.success(`🎉 第一轮摇号成功！`);
        setCurrentStatus('ROUND2_SCRAMBLE');
      } else {
        message.error('❌ 操作失败：' + res.message);
      }
    } catch (error: any) {
      hide();
      message.error('❌ 请求失败：' + error.message);
    } finally {
      setLoading(false);
    }
  };

  const handleEndActivity = async () => {
    setLoading(true);
    try {
      const response = await fetch(`/api/reservations/${activityId}/end`, { method: 'POST' });
      const res = await response.json();
      if (res.success) {
        message.success('🛑 活动已彻底结束！');
        setCurrentStatus('COMPLETED');
      } else {
        message.error('❌ 结束失败：' + res.message);
      }
    } catch (error: any) {
      message.error('❌ 请求失败：' + error.message);
    } finally {
      setLoading(false);
    }
  };

  // --------------------------------------------------------
  // 🎯 核心功能 3：发布全新排课
  // --------------------------------------------------------
  const handleCreateActivity = async (values: any) => {
    setLoading(true);
    try {
      const response = await fetch('/api/reservations/create', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(values)
      });
      const res = await response.json();
      if (res.success) {
        message.success('✅ 全新排课任务发布成功！');
        form.resetFields();
        setActivityId(res.data.activityId); // 自动切换到新活动的 ID
        setCurrentStatus('ROUND1_VOTING');
      } else {
        message.error('发布失败：' + res.message);
      }
    } catch (error: any) {
      message.error('网络请求失败');
    } finally {
      setLoading(false);
    }
  };

  // 表格的列配置
  const columns = [
    { title: '学号', dataIndex: 'studentId', key: 'studentId', width: 150 },
    { 
      title: '实验时间段', 
      key: 'timeSlot', 
      render: (text: any, record: any) => (
        <Text strong type="success">
          {formatTime(record.timeSlot?.periodStr)}
        </Text>
      )
    },
    { 
      title: '选中途径', 
      dataIndex: 'method', 
      key: 'method',
      render: (method: string) => (
        <Tag color={method === 'LOTTERY' ? 'blue' : 'orange'}>
          {method === 'LOTTERY' ? '摇号中签' : '拼手速捡漏'}
        </Tag>
      )
    },
    { 
      title: '选中时间', 
      dataIndex: 'createdAt', 
      key: 'createdAt',
      render: (date: string) => new Date(date).toLocaleString()
    },
  ];

  const resolveTie = async () => {
    const body: ResolveTieRequest = { slotIds: tieSlots, reason: tieReason };
    setLoading(true);
    try {
      const response=await fetch(`/api/reservations/${activityId}/resolve-tie`,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});
      const result=await response.json();
      if(!response.ok) throw new Error(result.message || '裁决失败');
      message.success(result.data.message); setTieSlots([]); setTieReason(''); await fetchCurrentActivityStats();
    } catch(error) {message.error((error as Error).message)} finally {setLoading(false)}
  };
  return (
    <div style={{ maxWidth: 1200, margin: '40px auto' }}>
      <Title level={2} style={{ textAlign: 'center', marginBottom: 30 }}>⚙️ 实验室排课中控系统</Title>
      
      <Tabs type="card" size="large">
        
        {/* 🏆 Tab 1: 数据看板与控制台 */}
        <Tabs.TabPane tab="📊 当前活动监控面板" key="1">
          {currentStatus === 'PENDING_ADMIN' && <Card title="平票裁决" style={{marginBottom:16}}>
        <p>请选择最终入选的 5 个时间段；高于分界票数的时间段必须保留。确认后将进行摇号并开放补选。</p>
        <Select mode="multiple" aria-label="裁决时间段" value={tieSlots} onChange={setTieSlots} style={{width:'100%',marginBottom:12}}
          options={slotStats.map(s=>({value:s.id,label:`${formatTime(s.periodStr)}（${s.voteCount}票）`}))} />
        <Input.TextArea aria-label="裁决原因" placeholder="填写裁决原因，将保留操作记录" value={tieReason} onChange={e=>setTieReason(e.target.value)} />
        <Popconfirm title="确认裁决并开始摇号？" onConfirm={resolveTie}>
          <Button type="primary" loading={loading} disabled={tieSlots.length!==5 || !tieReason.trim()} style={{marginTop:12}}>确认裁决</Button>
        </Popconfirm>
      </Card>}
      <Card bordered={false} >
            {/* 状态指示器 */}
            <Space style={{ marginBottom: 24, fontSize: 16 }} size="large">
              <Text strong>当前排课活动阶段：</Text>
              {currentStatus === 'ROUND1_VOTING' && <Tag color="blue" icon={<SyncOutlined spin />}>第一轮：海选投票中</Tag>}
              {currentStatus === 'ROUND2_SCRAMBLE' && <Tag color="warning" icon={<SyncOutlined spin />}>第二轮：拼手速抢课中</Tag>}
              {currentStatus === 'COMPLETED' && <Tag color="success">✅ 预约已彻底结束</Tag>}
            </Space>

            {/* 核心控制按钮区 */}
            <Card type="inner" title="阶段控制" style={{ backgroundColor: '#f8fafc', marginBottom: 24 }}>
              <Space size="large">
                <Popconfirm 
                  title="确定结束第一轮并开始摇号吗？" 
                  onConfirm={handleSettleLottery}
                  disabled={currentStatus !== 'ROUND1_VOTING'}
                >
                  <Button type="primary" danger size="large" icon={<PlayCircleOutlined />} loading={loading} disabled={currentStatus !== 'ROUND1_VOTING'}>
                    执行一键智能摇号
                  </Button>
                </Popconfirm>

                <Popconfirm 
                  title="结束将关闭所有抢课通道，确认结束？" 
                  onConfirm={handleEndActivity}
                  disabled={currentStatus === 'COMPLETED'}
                >
                  <Button type="default" danger size="large" icon={<StopOutlined />} loading={loading} disabled={currentStatus === 'COMPLETED'}>
                    彻底结束本次排课
                  </Button>
                </Popconfirm>
              </Space>
            </Card>

            {/* 👇 🌟 核心插入点 3：智能数据表格区：根据不同阶段，展示完全不同的监控面板 */}
            {currentStatus === 'ROUND1_VOTING' ? (
              // 📊 第一阶段专属：实时投票战况表
              <>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 16 }}>
                  <Title level={4} style={{ margin: 0 }}>📊 第一轮实时投票战况</Title>
                  <Button icon={<ReloadOutlined />} onClick={fetchCurrentActivityStats} loading={fetchingStats} type="primary" ghost>
                    刷新实时票数
                  </Button>
                </div>
                <Table 
                  dataSource={slotStats} 
                  rowKey="id" 
                  loading={fetchingStats}
                  pagination={false}
                  bordered
                  columns={[
                    { 
                      title: '开放时间段', 
                      dataIndex: 'periodStr', 
                      key: 'periodStr', 
                      render: (text: string) => <Tag color="blue" style={{ fontSize: '14px', padding: '4px 10px' }}>{formatTime(text)}</Tag>
                    },
                    { 
                      title: '当前已投人数', 
                      dataIndex: 'voteCount', 
                      key: 'voteCount', 
                      render: (count: number) => (
                        <Text strong style={{ color: '#ff4d4f', fontSize: '16px' }}>
                           {count || 0} 人
                        </Text>
                      ) 
                    }
                  ]}
                />
              </>
            ) : (
              // 🏆 第二阶段及以后专属：成功上岸具体名单
              <>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 16 }}>
                  <Title level={4} style={{ margin: 0 }}>🏆 成功上岸名单 ({records.length}人)</Title>
                  <Space>
                    <Button type="primary" onClick={exportToCSV} style={{ backgroundColor: '#10b981' }}>
                      ⬇️ 一键导出名单 (Excel)
                    </Button>
                    <Button icon={<ReloadOutlined />} onClick={fetchRecords} loading={fetchingRecords}>
                      刷新名单
                    </Button>
                  </Space>
                </div>
                <Table 
                  dataSource={records} 
                  columns={columns} 
                  rowKey="id" 
                  loading={fetchingRecords}
                  pagination={{ pageSize: 10 }}
                  bordered
                />
              </>
            )}
          </Card>
        </Tabs.TabPane>

        {/* 🚀 Tab 2: 发布新排课 */}
        <Tabs.TabPane tab="➕ 发布全新排课" key="2">
          <Card title="配置新一轮排课参数" bordered={false}>
            <Form form={form} layout="vertical" onFinish={handleCreateActivity}>
              <Form.Item label="活动标题" name="title" rules={[{ required: true, message: '请输入活动标题' }]}>
                <Input placeholder="例如：第13期创意电子设计训练营排课" size="large" />
              </Form.Item>
              
              <Form.Item label="每个时间段容量 (人数)" name="capacity" rules={[{ required: true, message: '请输入容量' }]} initialValue={30}>
                <InputNumber min={1} max={100} size="large" style={{ width: '100%' }} />
              </Form.Item>

              <Form.Item label="开放的时间段" name="slots" rules={[{ required: true, message: '请至少选择一个时间段' }]}>
                <Select
                  mode="multiple"
                  size="large"
                  placeholder="请点选本次开放的实验室时间段"
                  options={ALL_SLOT_OPTIONS}
                  // 🌟 神奇的下拉框自定义渲染，直接在菜单顶部注入控制按钮
                  popupRender={(menu) => (
                    <>
                      <div style={{ 
                        padding: '10px 16px', 
                        borderBottom: '1px solid #f0f0f0', 
                        display: 'flex', 
                        justifyContent: 'space-between',
                        backgroundColor: '#fafafa'
                      }}>
                        <a 
                          onClick={() => form.setFieldsValue({ slots: ALL_SLOT_VALUES })} 
                          style={{ fontWeight: 'bold', color: '#1677ff', cursor: 'pointer' }}
                        >
                          ✓ 一键全选所有时间段
                        </a>
                        <a 
                          onClick={() => form.setFieldsValue({ slots: [] })} 
                          style={{ color: '#ff4d4f', cursor: 'pointer' }}
                        >
                          ✗ 清空
                        </a>
                      </div>
                      {menu}
                    </>
                  )}
                />
              </Form.Item>

              <Form.Item>
                <Button type="primary" htmlType="submit" size="large" icon={<PlusOutlined />} loading={loading} block style={{ height: 50, fontSize: 18 }}>
                  立即发布新排课
                </Button>
              </Form.Item>
            </Form>
          </Card>
        </Tabs.TabPane>

      </Tabs>
    </div>
  );
}