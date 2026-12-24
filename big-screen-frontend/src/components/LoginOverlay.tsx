import { apiFetch as fetch } from '../../../shared/request'
import React, { useState } from 'react';

export default function LoginOverlay({ onLoginSuccess, onClose }: { onLoginSuccess: () => void, onClose: () => void }) {
  const [studentId, setStudentId] = useState('');
  const [password, setPassword] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');

  const handleLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!studentId || !password) {
      setError('学号和密码不能为空！');
      return;
    }

    setLoading(true);
    setError('');

    try {
      const response = await fetch('/api/reservations/login', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ studentId, password }),
      });
      const res = await response.json();

      if (res.success) {
        // 🌟 登录成功！把真实的学号存入浏览器的本地仓库
        localStorage.setItem('studentId', res.data.student.studentId);
        localStorage.setItem('studentName', res.data.student.name);
        
        // 通知外部组件，门锁已开！
        onLoginSuccess();
      } else {
        setError(res.message || '登录失败，请检查学号或密码');
      }
    } catch (err) {
      setError('网络请求失败，请检查后端是否正常启动');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="fixed inset-0 z-[999] flex items-center justify-center bg-slate-950 bg-opacity-95 backdrop-blur-md">
      <div className="bg-slate-900 border border-sky-500/30 p-8 rounded-2xl shadow-[0_0_50px_rgba(56,189,248,0.1)] w-[400px]">
        <button onClick={onClose} className="float-right" aria-label="关闭登录">关闭</button>
        <h2 className="text-3xl font-bold text-center text-transparent bg-clip-text bg-gradient-to-r from-sky-400 to-blue-500 mb-6">
          实验室排课系统
        </h2>
        
        <form onSubmit={handleLogin} className="flex flex-col gap-4">
          <div>
            <label className="block text-slate-400 text-sm font-bold mb-2">学号</label>
            <input
              type="text"
              value={studentId}
              onChange={(e) => setStudentId(e.target.value)}
              placeholder="请输入学号"
              className="w-full bg-slate-800 border border-slate-700 text-slate-200 px-4 py-3 rounded-lg focus:outline-none focus:border-sky-500 transition-colors"
            />
          </div>
          
          <div>
            <label className="block text-slate-400 text-sm font-bold mb-2">密码</label>
            <input
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder="请输入密码"
              className="w-full bg-slate-800 border border-slate-700 text-slate-200 px-4 py-3 rounded-lg focus:outline-none focus:border-sky-500 transition-colors"
            />
          </div>

          {error && <div className="text-red-400 text-sm text-center font-bold">{error}</div>}

          <button
            type="submit"
            disabled={loading}
            className="w-full mt-4 bg-gradient-to-r from-sky-600 to-blue-600 text-white font-bold py-3 px-4 rounded-lg hover:shadow-lg hover:shadow-sky-500/30 transition-all disabled:opacity-50"
          >
            {loading ? '正在验证身份...' : '进入系统'}
          </button>
        </form>
      </div>
    </div>
  );
}