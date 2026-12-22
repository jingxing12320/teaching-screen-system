import { Entity, PrimaryGeneratedColumn, Column } from 'typeorm';
// 记录一次排课任务（例如：电路电子学实验-第1次）
@Entity()
export class ReservationActivity {
  @PrimaryGeneratedColumn()
  id: number;

  @Column()
  title: string; // 活动名称，如 "电路电子学实验 - 第一次（2小时）"

  // 极其关键的“状态机”，严格控制当前所处的阶段
// 👇 换成这样（让它变成普通的字符串列）👇
  @Column({ type: 'varchar', default: 'ROUND1_VOTING' })
  status: string;

  @Column({ type: 'datetime', nullable: true })
  round1EndTime: Date; // 第一轮投票截止时间（用于系统自动截断）

  @Column({ default: 60 })
  capacityPerSlot: number; // 每个时间段的容量（2个教室，默认约 60 人）
}