import { apiFetch as fetch } from '../../../shared/request'
import React, { useState, useEffect } from 'react';

export default function ScrambleReservationModal({ isOpen, onClose }: { isOpen: boolean, onClose: () => void }) {
  const [loadingId, setLoadingId] = useState<number | null>(null);
  
  // 🌟 新增：用来存后端拿回来的真实数据
  const [activity, setActivity] = useState<any>(null);
  const [slots, setSlots] = useState<any[]>([]);
  const [loading, setLoading] = useState(false);

  // 每次弹窗打开时，去后端拿最新的库存数据
  useEffect(() => {
    if (isOpen) {
      fetchScrambleSlots();
    }
  }, [isOpen]);

  const fetchScrambleSlots = async () => {
    setLoading(true);
    try {
      const res = await fetch('/api/reservations/scramble/slots');
      const json = await res.json();
      if (json.success && json.data.activity) {
        setActivity(json.data.activity);
        setSlots(json.data.slots);
      }
    } catch (error) {
      console.error('获取抢课数据失败', error);
    } finally {
      setLoading(false);
    }
  };

  const handleGrab = async (slotId: number) => {
    // 🌟 核心魔法：抢课比拼的是手速，直接静默提取学号，省去学生输入的步骤！
    const currentStudentId = localStorage.getItem('studentId');

    if (!currentStudentId) {
      alert('⚠️ 登录状态异常，请刷新网页重新登录！');
      return;
    }

    setLoadingId(slotId);
    try {
      const response = await fetch(`/api/reservations/${activity.id}/scramble`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ 
          studentId: currentStudentId, // 👈 完美绑定！
          slotId: slotId 
        }), 
      });
      const res = await response.json();
      
      if (res.success) {
        alert('🎉 ' + res.data.message);
        fetchScrambleSlots(); // 刷新进度条
      } else {
        alert('❌ ' + res.message);
      }
    } catch (error) {
      alert('❌ 网络请求失败');
    } finally {
      setLoadingId(null);
    }
  };

  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-[100] flex items-center justify-center bg-black/80 backdrop-blur-sm">
      <div className="bg-slate-900 border border-orange-500/50 rounded-2xl p-6 w-[700px] shadow-[0_0_40px_rgba(249,115,22,0.2)] flex flex-col max-h-[90vh]">
        
        <div className="flex justify-between items-center mb-6 border-b border-slate-700 pb-4">
          <div>
            <h2 className="text-3xl font-black text-transparent bg-clip-text bg-gradient-to-r from-orange-400 to-red-500 flex items-center gap-2">
              第二轮：即选即得⚡
            </h2>
            <p className="text-slate-400 text-sm mt-2">
              教室剩余容量实时刷新。<span className="text-red-400 font-bold">手慢无！</span>
            </p>
          </div>
          <button onClick={onClose} className="text-slate-400 hover:text-white text-3xl">&times;</button>
        </div>

        {/* 状态拦截器 */}
        {loading && slots.length === 0 ? (
          <div className="text-center py-20 text-orange-400">正在连接服务器获取最新库存...</div>
        ) : !activity || activity.status !== 'ROUND2_SCRAMBLE' ? (
          <div className="text-center py-20 text-slate-500 text-xl font-bold">⚠️ 当前不在第二轮抢课阶段！</div>
        ) : slots.length === 0 ? (
           <div className="text-center py-20 text-slate-500 text-xl font-bold">未找到开放的时间段，请联系管理员</div>
        ) : (
          <div className="flex-1 overflow-auto space-y-4 pr-2">
            {slots.map(slot => {
              // 🌟 这里用真实的活动容量和已订人数来计算
              const capacity = activity.capacityPerSlot;
              const isFull = slot.currentBooked >= capacity;
              const remaining = capacity - slot.currentBooked;
              const percent = (slot.currentBooked / capacity) * 100;

              return (
                <div 
                  key={slot.id} 
                  className={`p-4 rounded-xl border flex items-center justify-between transition-all ${
                    isFull 
                      ? 'bg-slate-800/50 border-slate-700 opacity-60 grayscale' 
                      : 'bg-slate-800 border-orange-500/30 hover:border-orange-500 hover:shadow-[0_0_15px_rgba(249,115,22,0.15)]'
                  }`}
                >
                  <div className="flex-1 mr-6">
                    <div className="flex justify-between items-end mb-2">
                      <span className="text-xl font-bold text-slate-200">{slot.periodStr}</span>
                      <span className={`text-sm font-bold ${isFull ? 'text-slate-500' : (remaining <= 3 ? 'text-red-400 animate-pulse' : 'text-orange-400')}`}>
                        {isFull ? '已满员' : `仅剩 ${remaining} 个名额`}
                      </span>
                    </div>
                    
                    <div className="h-2 w-full bg-slate-700 rounded-full overflow-hidden">
                      <div 
                        className={`h-full rounded-full transition-all duration-500 ${isFull ? 'bg-slate-500' : 'bg-gradient-to-r from-orange-400 to-red-500'}`}
                        style={{ width: `${percent}%` }}
                      ></div>
                    </div>
                    <div className="text-xs text-slate-500 mt-1">
                      当前已选：{slot.currentBooked} / {capacity} 人
                    </div>
                  </div>

                  <button
                    onClick={() => handleGrab(slot.id)}
                    disabled={isFull || loadingId === slot.id}
                    className={`px-8 py-3 rounded-lg font-black tracking-widest transition-all ${
                      isFull
                        ? 'bg-slate-700 text-slate-500 cursor-not-allowed'
                        : 'bg-gradient-to-r from-orange-500 to-red-600 text-white hover:scale-105 hover:shadow-lg hover:shadow-red-500/40 active:scale-95'
                    }`}
                  >
                    {loadingId === slot.id ? '拼命中...' : (isFull ? '已抢空' : '抢！')}
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}