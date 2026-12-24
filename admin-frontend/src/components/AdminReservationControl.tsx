import { apiFetch as fetch } from '../../../shared/request'
import React, { useState } from 'react';

// 假设传入的是当前预约活动的数据
export default function AdminReservationControl({ activityId, currentStatus }: { activityId: number, currentStatus: string }) {
  const [loading, setLoading] = useState(false);
  const [message, setMessage] = useState('');

  // 触发核心摇号算法的函数
  const handleSettleLottery = async () => {
    if (!window.confirm('确定要结束第一轮投票并开始摇号吗？此操作不可逆！')) return;
    
    setLoading(true);
    setMessage('系统正在疯狂摇号中...');
    
    try {
      // 调用我们刚在后端写好的接口
      const response = await fetch(`/api/reservations/${activityId}/settle`, {
        method: 'POST',
      });
      const res = await response.json();
      
      if (res.success) {
        // 如果后端返回了平票警告
        if (res.data.message.includes('平票')) {
          setMessage(`⚠️ ${res.data.message}`);
          // 提示：接下来前端需要刷新页面，展示“处理平票”的新 UI
        } else {
          setMessage(`🎉 ${res.data.message} (共 ${res.data.luckyCount} 人幸运中签)`);
        }
      } else {
        setMessage('❌ 操作失败：' + res.message);
      }
    } catch (error) {
      setMessage('❌ 网络请求失败');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="bg-white rounded-lg shadow-md p-6 border border-gray-200 mt-6">
      <h3 className="text-xl font-bold text-gray-800 border-b pb-3 mb-4">
        ⚙️ 预约活动主控台
      </h3>

      {/* 状态指示器 */}
      <div className="flex items-center gap-4 mb-6">
        <span className="text-gray-600 font-medium">当前阶段：</span>
        {currentStatus === 'ROUND1_VOTING' && <span className="px-3 py-1 bg-blue-100 text-blue-700 rounded-full text-sm font-bold animate-pulse">第一轮：海选投票中</span>}
        {currentStatus === 'PENDING_ADMIN' && <span className="px-3 py-1 bg-red-100 text-red-700 rounded-full text-sm font-bold">⚠️ 出现平票：等待管理员裁决</span>}
        {currentStatus === 'ROUND2_SCRAMBLE' && <span className="px-3 py-1 bg-orange-100 text-orange-700 rounded-full text-sm font-bold">第二轮：拼手速抢课中</span>}
        {currentStatus === 'COMPLETED' && <span className="px-3 py-1 bg-green-100 text-green-700 rounded-full text-sm font-bold">✅ 预约已结束</span>}
      </div>

      {/* 核心控制按钮区 */}
      <div className="bg-gray-50 p-4 rounded-md border border-gray-200">
        <p className="text-sm text-gray-500 mb-3">
          当第一轮倒计时结束，或需要提前结束投票时，请点击下方按钮。系统将自动选出 Top 5 时间段并进行公平抽签。
        </p>
        
        {/* 只有在第一轮投票时，这个按钮才可用 */}
        <button
          onClick={handleSettleLottery}
          disabled={loading || currentStatus !== 'ROUND1_VOTING'}
          className={`flex items-center justify-center gap-2 px-6 py-3 rounded-md text-white font-bold transition-all ${
            currentStatus === 'ROUND1_VOTING' 
              ? 'bg-red-600 hover:bg-red-700 shadow-lg hover:shadow-xl hover:-translate-y-0.5' 
              : 'bg-gray-400 cursor-not-allowed'
          }`}
        >
          {loading ? (
            <span className="animate-spin">⏳</span>
          ) : (
            <span>🎲</span>
          )}
          {loading ? '摇号算法执行中...' : '结束第一轮投票 · 一键智能摇号'}
        </button>

        {/* 结果反馈 */}
        {message && (
          <div className={`mt-4 p-3 rounded-md text-sm font-medium ${message.includes('❌') || message.includes('⚠️') ? 'bg-red-50 text-red-700 border border-red-200' : 'bg-green-50 text-green-700 border border-green-200'}`}>
            {message}
          </div>
        )}
      </div>
    </div>
  );
}