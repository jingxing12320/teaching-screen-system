import { Controller, Get, Post, Body } from '@nestjs/common';
import * as fs from 'fs';
import * as path from 'path';

// 🌟 搞一个本地小文件当“数据库”，彻底解决重启失忆问题！
const DB_FILE = path.join(process.cwd(), 'screen-config.json');

// 初始默认数据
let globalConfig = {
  kpi: {
    selected: ['involvedClasses', 'involvedMajors', 'attendance'],
    available: [
      'courseTotals', 'currentClassHours', 'attendance', 'utilization', 
      'projectCount', 'participantCount', 'labCount', 'activeLabs', 
      'completionRate', 'totalPlannedAttendance', 'totalClassHours', 
      'totalCourses', 'involvedMajors', 'involvedClasses', 'avgStudentsPerCourse'
    ]
  },
  middleCharts: ['bar', 'donut'] // 默认兜底：柱状图和环形图
};

// 💡 启动魔法：如果本地有“数据库”文件，就读取它；没有就用上面的默认值
if (fs.existsSync(DB_FILE)) {
  try {
    const savedData = fs.readFileSync(DB_FILE, 'utf8');
    globalConfig = JSON.parse(savedData);
    console.log('✅ 成功从本地数据库恢复大屏配置！');
  } catch (error) {
    console.error('❌ 读取配置文件失败，使用默认配置。');
  }
}

@Controller('settings') 
export class FigureController {

  @Get('config')
  getConfig() {
    return globalConfig;
  }

  @Post('config')
  updateConfig(@Body() body: any) {
    console.log('📦 收到前端发来的新配置包裹：', body);
    
    // 1. 更新 KPI 配置
    if (body.kpi && body.kpi.selected) {
      globalConfig.kpi.selected = body.kpi.selected;
    }
    
    // 2. 🌟 终极防弹逻辑：处理双图表配置
    if (body.middleCharts) {
      // 解决前端 Ant Design 表单有时传数组 ['pie', 'line']，有时传对象 { '0': 'pie', '1': 'line' } 的坑
      const charts = Array.isArray(body.middleCharts) 
        ? body.middleCharts 
        : Object.values(body.middleCharts);
        
      if (charts.length >= 2) {
        // 强制转换为字符串数组，精准卡住两个坑位
        globalConfig.middleCharts = [String(charts[0]), String(charts[1])];
      }
    }
    
    // 💾 核心魔法：把新配置写入本地 JSON 文件！
    // 这样哪怕你拔了服务器电源再插上，它依然记得你选了什么图表！
    try {
      fs.writeFileSync(DB_FILE, JSON.stringify(globalConfig, null, 2), 'utf8');
      console.log('💾 配置已永久保存到 screen-config.json');
    } catch (error) {
      console.error('❌ 保存配置到文件失败：', error);
    }
    
    return { success: true, message: '大屏配置保存成功！', data: globalConfig };
  }
}