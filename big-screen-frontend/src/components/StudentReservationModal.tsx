import { apiFetch as fetch } from '../../../shared/request'
import React, { useState, useEffect } from 'react';

const DAYS = ['周一', '周二', '周三', '周四', '周五'];
const PERIODS = [
  { id: 1, name: '第1-2节\n(08:30-10:05)' },
  { id: 2, name: '第3-4节\n(10:25-12:00)' },
  { id: 3, name: '第5-6节\n(14:00-15:35)' },
  { id: 4, name: '第7-8节\n(15:55-17:30)' },
];

export default function StudentReservationModal({ isOpen, onClose }: { isOpen: boolean, onClose: () => void }) {
  const [selectedSlots, setSelectedSlots] = useState<string[]>([]);
  const [activity, setActivity] = useState<any>(null);
  const [availableSlots, setAvailableSlots] = useState<any[]>([]);
  const [loading, setLoading] = useState(false);
  
  // 🌟 新增：用于存储“我的摇号结果”的状态
  const [myResult, setMyResult] = useState<any>(null);
  const [checkingResult, setCheckingResult] = useState(false);

  useEffect(() => {
    let interval: ReturnType<typeof setInterval>;;
    if (isOpen) {
      fetchCurrentActivity(); // 第一次打开，正常拉取
      setSelectedSlots([]);
      setMyResult(null);

      // 🌟 开启心跳轮询：每隔 3 秒悄悄刷新一次状态！
      interval = setInterval(() => {
        // 传入 true，代表静默刷新，用户无感知
        fetchCurrentActivity(true); 
      }, 3000);
    }
    // 弹窗关闭时，立刻销毁定时器，节省性能
    return () => {
      if (interval) clearInterval(interval);
    };
  }, [isOpen]);

  // 加一个 isSilent 参数，默认为 false
  const fetchCurrentActivity = async (isSilent = false) => {
    if (!isSilent) setLoading(true); // 如果是静默刷新，就不显示 loading 动画
    try {
      const res = await fetch('/api/reservations/current');
      const json = await res.json();
      if (json.success && json.data.activity) {
        const fetchedActivity = json.data.activity;
        setActivity(fetchedActivity);
        setAvailableSlots(json.data.slots);

        // 如果状态变了，立刻去查成绩！
        if (fetchedActivity.status !== 'ROUND1_VOTING') {
          checkMyResult(fetchedActivity.id, isSilent);
        }
      }
    } catch (error) {
      console.error('获取最新排课失败', error);
    } finally {
      if (!isSilent) setLoading(false);
    }
  };

  // 查成绩的具体函数 (加上 isSilent 参数，默认 false)
  const checkMyResult = async (activityId: number, isSilent = false) => {
    const currentStudentId = localStorage.getItem('studentId');
    if (!currentStudentId) return;

    // 🌟 核心防闪烁：如果是在后台静默轮询，绝不触发 UI 的 Loading 状态！
    if (!isSilent) setCheckingResult(true); 
    
    try {
      const res = await fetch(`/api/reservations/${activityId}/result?studentId=${currentStudentId}`);
      const json = await res.json();
      if (json.success && json.data) {
        setMyResult(json.data); 
      } else {
        setMyResult(null); 
      }
    } catch (error) {
      console.error('查询结果失败', error);
    } finally {
      // 🌟 只有非静默时，才去解除 Loading 状态
      if (!isSilent) setCheckingResult(false); 
    }
  };

  // 🌟 新增：时间段格式化小工具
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

  const toggleSlot = (slotKey: string) => {
    setSelectedSlots(prev => {
      if (prev.includes(slotKey)) return prev.filter(s => s !== slotKey);
      if (prev.length >= 3) {
        alert('最多只能选择 3 个意向时间段哦！');
        return prev;
      }
      return [...prev, slotKey];
    });
  };

  const handleSubmit = async () => {
    const currentStudentId = localStorage.getItem('studentId');
    if (!currentStudentId) return alert('⚠️ 请重新登录！');
    if (selectedSlots.length === 0) return alert('请选择时间段！');

    // 🌟 透视眼 1：看看翻译前是什么
    console.log("👉 [前端] 学生勾选的文字标签:", selectedSlots);

    const realSlotIds = selectedSlots.map(key => {
      const slot = availableSlots.find((s: any) => s.periodStr === key);
      // 🌟 容错机制：有的数据库主键叫 id，有的叫 timeSlotId，咱们全兼容！
      return slot ? (slot.id || slot.timeSlotId) : null;
    }).filter(id => id !== null);

    // 🌟 透视眼 2：看看翻译后是什么
    console.log("👉 [前端] 翻译给后端的真实 ID:", realSlotIds);

    if (realSlotIds.length === 0) {
       return alert('❌ 致命错误：未能成功将文字转化为数据库ID，请按 F12 截图给开发者！');
    }

    try {
      const response = await fetch(`/api/reservations/${activity.id}/vote`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        // 明确发出去的叫 "slots"
        body: JSON.stringify({ studentId: currentStudentId, slots: realSlotIds }),
      });
      const res = await response.json();
      
      if (res.success) {
        alert('🎉 ' + res.data.message);
        onClose(); // 提交成功后关闭弹窗
      } else {
        alert('❌ 提交失败：' + res.message);
      }
    } catch (error) {
      alert('❌ 网络请求失败，请检查后端是否正常！');
    }
  };

  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-[100] flex items-center justify-center bg-black/80 backdrop-blur-sm">
      <div className="bg-slate-900 border border-sky-500/50 rounded-2xl p-6 w-[800px] shadow-[0_0_40px_rgba(56,189,248,0.2)] flex flex-col">
        
        <div className="flex justify-between items-center mb-6 border-b border-slate-700 pb-4">
          <div>
            <h2 className="text-2xl font-bold text-transparent bg-clip-text bg-gradient-to-r from-sky-400 to-blue-500">
              {activity ? activity.title : '拉取排课数据中...'}
            </h2>
            <p className="text-slate-400 text-sm mt-1">
              实验预约通道
            </p>
          </div>
          <button onClick={onClose} className="text-slate-400 hover:text-white text-3xl">&times;</button>
        </div>

        {loading ? (
          <div className="text-center py-20 text-sky-400">正在连接服务器获取最新排课表...</div>
        ) : !activity ? (
          <div className="text-center py-20 text-slate-500">当前暂无开放的排课任务</div>
        ) : activity.status !== 'ROUND1_VOTING' ? (
          // 👇 🌟 放榜界面：根据 myResult 渲染中签或落榜的 UI 👇
          <div className="flex flex-col items-center justify-center py-12">
            {checkingResult ? (
              <div className="text-sky-400 text-lg animate-pulse">正在紧张查询你的摇号结果...</div>
            ) : myResult ? (
              // 🏆 中签界面
              <div className="bg-emerald-500/10 border border-emerald-500/50 p-8 rounded-2xl text-center shadow-[0_0_40px_rgba(16,185,129,0.2)] w-3/4 transform transition-all hover:scale-105">
                <div className="text-6xl mb-4">🎉</div>
                <h3 className="text-3xl font-black text-emerald-400 mb-4 tracking-widest">恭喜你中签！</h3>
                <div className="bg-slate-900/50 p-4 rounded-xl inline-block text-left border border-emerald-500/30">
                  <p className="text-slate-300 text-lg mb-2">
                    实验时间：<span className="font-bold text-emerald-400 text-xl ml-2">{formatTime(myResult.timeSlot?.periodStr)}</span>
                  </p>
                  <p className="text-slate-300 text-lg">
                    实验教室：<span className="font-bold text-emerald-400 text-xl ml-2">西116 实验室</span>
                  </p>
                </div>
              </div>
            ) : (
              // 🥲 落榜界面
              <div className="bg-slate-800/50 border border-slate-700 p-8 rounded-2xl text-center w-3/4 shadow-xl">
                 <div className="text-6xl mb-4 opacity-80"> </div>
                 <h3 className="text-2xl font-bold text-slate-300 mb-2">很遗憾，第一轮未中签</h3>
                 <p className="text-orange-400 text-lg font-bold mt-4 bg-orange-500/10 inline-block px-4 py-2 rounded-lg border border-orange-500/20">
                   ⚡ 请关闭此窗口，准备在第二轮选择剩余时段！
                 </p>
              </div>
            )}
          </div>
        ) : (
          /* 第一轮还在进行中，显示原本的课表选择器 */
          <div className="flex-1 overflow-auto pr-2">
            <div className="grid grid-cols-6 gap-2 text-center">
              <div className="font-bold text-slate-400 p-2"></div>
              {DAYS.map(day => (
                <div key={day} className="font-bold text-slate-200 bg-slate-800 p-2 rounded-lg">{day}</div>
              ))}
              {PERIODS.map(period => (
                <React.Fragment key={period.id}>
                  <div className="flex items-center justify-center font-bold text-slate-400 bg-slate-800/50 p-2 rounded-lg whitespace-pre-line text-xs">
                    {period.name}
                  </div>
                  {DAYS.map(day => {
                    const slotKey = `${day}-${period.id}`;
                    // 🌟 核心修改 1：通过 find 找到具体的对象，这样才能把里面的 voteCount 拿出来
                    const slotData = availableSlots.find((s: any) => s.periodStr === slotKey);
                    const isPublished = !!slotData; 
                    const isSelected = selectedSlots.includes(slotKey);

                    return (
                      <button
                        key={slotKey}
                        disabled={!isPublished}
                        onClick={() => toggleSlot(slotKey)}
                        className={`p-2 rounded-lg transition-all duration-300 border h-16 flex flex-col items-center justify-center ${
                          !isPublished ? 'bg-slate-800/20 border-transparent text-slate-700 cursor-not-allowed' 
                          : isSelected ? 'bg-sky-600/20 border-sky-400 shadow-[0_0_15px_rgba(56,189,248,0.4)] text-sky-300 font-bold scale-105' 
                          : 'bg-slate-800 border-slate-600 text-slate-400 hover:border-sky-500/50 hover:bg-slate-700 cursor-pointer'
                        }`}
                      >
                        {/* 🌟 核心修改 2：把原本单调的纯文字，换成带票数的两行显示 */}
                        {isPublished ? (
                          <>
                            <span>{isSelected ? '已选' : '可选'}</span>
                            {activity?.status === 'ROUND1_VOTING' && (
                              <span className={`text-[10px] mt-1 ${isSelected ? 'text-sky-300' : 'text-green-400/80'}`}>
                                 {slotData.voteCount || 0} 人已选
                              </span>
                            )}
                          </>
                        ) : (
                          '未开放'
                        )}
                      </button>
                    );
                  })}
                </React.Fragment>
              ))}
            </div>
          </div>
        )}

        {/* 底部栏 */}
        <div className="mt-6 pt-4 border-t border-slate-700 flex justify-between items-center">
          <div className="text-slate-400">
            {activity?.status === 'ROUND1_VOTING' && (
              <>已选意向：<span className="text-sky-400 font-bold text-lg">{selectedSlots.length}</span> / 3</>
            )}
          </div>
          <button
            onClick={activity?.status === 'ROUND1_VOTING' ? handleSubmit : onClose}
            disabled={activity?.status === 'ROUND1_VOTING' && selectedSlots.length === 0}
            className={`px-6 py-2 rounded-lg font-bold shadow-lg transition-all disabled:opacity-50 disabled:cursor-not-allowed ${
              activity?.status === 'ROUND1_VOTING' 
                ? 'bg-gradient-to-r from-sky-600 to-blue-600 text-white hover:shadow-sky-500/50 hover:scale-105'
                : 'bg-slate-700 text-slate-200 hover:bg-slate-600'
            }`}
          >
            {activity?.status === 'ROUND1_VOTING' ? '提交我的志愿' : '关闭窗口'}
          </button>
        </div>
      </div>
    </div>
  );
}